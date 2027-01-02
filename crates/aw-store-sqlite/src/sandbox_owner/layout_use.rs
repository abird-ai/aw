//! Live local layout users. The original Store connection serializes
//! admission with structural changes.

use super::open_binding_in;
use crate::{
    agent_owner::{self, AgentKey},
    db, workspace_writer, Error, PrincipalId, Result, SessionParticipationAction, SessionStore,
    StoreMode,
};
use aw_agent_core::AgentExecutionBinding;
use rusqlite::{params, Connection};
use std::path::Path;

/// Move the local layout pin into the actual worker or managed Process,
/// not its caller's wait. This is not durable custody for effects that can
/// outlive the owner or for descendants outside its Scope.
#[must_use]
pub struct SandboxLayoutUse {
    store: SessionStore,
    paths: PinnedPaths,
    release_on_drop: bool,
}

/// Exact keys in the owner's temp table, never a durable Process identity.
pub(super) struct PinnedPaths {
    root: String,
    cwd: String,
}

pub(crate) fn require_ambient_admission_in(
    conn: &Connection,
    agent: AgentKey<'_>,
) -> Result<(String, String)> {
    open_binding_in(conn, agent)?;
    agent_owner::require_future_admission(conn, agent)
}

pub(crate) fn require_layout_actor_in(
    c: &Connection,
    actor: &PrincipalId,
    agent: AgentKey<'_>,
    writer_epoch: u64,
    view: [u8; 32],
) -> Result<()> {
    workspace_writer::verify_writer_epoch_for_session(c, agent.session, writer_epoch)?;
    let access = agent_owner::authorize_access(c, actor, agent, SessionParticipationAction::View)?;
    if access.access_generation != view {
        return Err(Error::Denied("native layout Actor authority changed"));
    }
    Ok(())
}

// Recovery reads the exact immutable backing paths without reopening admission.
pub(crate) fn backing_paths_in(conn: &Connection, session: &str) -> Result<(String, String)> {
    db(conn.query_row(
        "SELECT json_extract(binding_json,'$.tool_root'),
                json_extract(binding_json,'$.working_directory') FROM sessions WHERE id=?1",
        [session],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ))
}

impl PinnedPaths {
    pub(super) fn acquire_in(conn: &Connection, root: String, cwd: String) -> Result<Self> {
        let key = |path: String| match super::lexical_layout_path(&path) {
            std::borrow::Cow::Borrowed(_) => path,
            std::borrow::Cow::Owned(key) => key,
        };
        let (root, cwd) = (key(root), key(cwd));
        let mut pin = db(conn.prepare_cached(
            "INSERT INTO temp.sandbox_layout_users(path,users) VALUES(?1,1)
             ON CONFLICT(path) DO UPDATE SET users=users+1",
        ))?;
        db(pin.execute([&root]))?;
        if cwd != root {
            db(pin.execute([&cwd]))?;
        }
        Ok(Self { root, cwd })
    }
}

impl SandboxLayoutUse {
    pub(super) fn new(store: SessionStore, paths: PinnedPaths, release_on_drop: bool) -> Self {
        Self {
            store,
            paths,
            release_on_drop,
        }
    }

    pub(super) fn release(mut self) {
        self.release_on_drop = true;
    }
}

impl SessionStore {
    /// Check the configured root and pin the Agent's known layout for
    /// in-process work. The caller still owns native Tool/observer authority.
    pub fn hold_native_sandbox_layout(
        &self,
        binding: &AgentExecutionBinding,
        tool_root: &Path,
    ) -> Result<SandboxLayoutUse> {
        self.hold_bound_layout(binding, tool_root, |_, _| Ok(()))
            .map(|(pin, ())| pin)
    }

    /// Authorize a synchronous native Tool probe before Job reservation.
    /// The caller still supplies the Tool grant.
    pub fn hold_native_tool_layout(
        &self,
        actor: &PrincipalId,
        binding: &AgentExecutionBinding,
        tool_root: &Path,
    ) -> Result<SandboxLayoutUse> {
        self.pin_native_tool_layout(actor, binding, tool_root)
            .map(|(pin, _, _)| pin)
    }

    fn pin_native_tool_layout(
        &self,
        actor: &PrincipalId,
        binding: &AgentExecutionBinding,
        tool_root: &Path,
    ) -> Result<(SandboxLayoutUse, u64, [u8; 32])> {
        let (pin, (epoch, view)) = self.hold_bound_layout(binding, tool_root, |tx, agent| {
            let access =
                agent_owner::authorize_access(tx, actor, agent, SessionParticipationAction::View)?;
            let writer = workspace_writer::require_workspace_writer_for_session(tx, agent.session)?;
            Ok((writer.writer_epoch, access.access_generation))
        })?;
        Ok((pin, epoch, view))
    }

    /// Capture the original writer and Actor grant in the same read as the pin.
    /// The worker rechecks admission once, before I/O, without acquiring a new pin.
    pub fn prepare_native_tool_worker(
        &self,
        actor: &PrincipalId,
        binding: &AgentExecutionBinding,
        tool_root: &Path,
    ) -> Result<(
        SandboxLayoutUse,
        impl FnOnce() -> Result<()> + Send + 'static,
    )> {
        let (pin, epoch, view) = self.pin_native_tool_layout(actor, binding, tool_root)?;
        let store = self.clone();
        let actor = actor.clone();
        let session = binding.session_id().to_owned();
        let branch = binding.branch_id().to_owned();
        Ok((pin, move || {
            let mut conn = store.coordination_connection()?;
            crate::coordination::validate_ordinary_access(&conn)?;
            let tx = db(conn.transaction())?;
            let agent = AgentKey::new(&session, &branch);
            require_layout_actor_in(&tx, &actor, agent, epoch, view)?;
            require_ambient_admission_in(&tx, agent).map(drop)
        }))
    }

    pub(crate) fn hold_bound_layout<T>(
        &self,
        binding: &AgentExecutionBinding,
        tool_root: &Path,
        authorize: impl FnOnce(&Connection, AgentKey<'_>) -> Result<T>,
    ) -> Result<(SandboxLayoutUse, T)> {
        let agent = AgentKey::new(binding.session_id(), binding.branch_id());
        self.hold_ambient_sandbox_layout(agent, tool_root, |tx| {
            if agent_owner::canonical_ref(tx, agent)? != binding.canonical_ref() {
                return Err(Error::Denied("native layout Agent binding changed"));
            }
            authorize(tx, agent)
        })
    }

    pub(crate) fn hold_ambient_sandbox_layout<T>(
        &self,
        agent: AgentKey<'_>,
        tool_root: &Path,
        authorize: impl FnOnce(&Connection) -> Result<T>,
    ) -> Result<(SandboxLayoutUse, T)> {
        if self.inner.mode == StoreMode::TrustedLocalDirect {
            return Err(Error::Denied(
                "native layout custody requires a single Store owner",
            ));
        }
        // Main DB is read-only here; only the exclusive owner's temp table changes.
        let mut conn = self.coordination_connection()?;
        crate::coordination::validate_ordinary_access(&conn)?;
        let tx = db(conn.transaction())?;
        let admission = authorize(&tx)?;
        let (root, cwd) = require_ambient_admission_in(&tx, agent)?;
        // Path equality handles lexical separators (e.g. a delegated
        // worktree's trailing slash), without resolving physical aliases.
        if tool_root != Path::new(&root) {
            return Err(Error::Denied(
                "native Tool root differs from its Store layout",
            ));
        }
        let paths = PinnedPaths::acquire_in(&tx, root, cwd)?;
        db(tx.commit())?;
        Ok((SandboxLayoutUse::new(self.clone(), paths, true), admission))
    }
}

impl Drop for SandboxLayoutUse {
    fn drop(&mut self) {
        if !self.release_on_drop {
            return;
        }
        // No durable write, TTL, or owner handoff. Even if the caller detached,
        // the guard pins the Store's original owner.lock until here.
        let release = || -> Result<()> {
            let mut conn = self
                .store
                .inner
                .conn
                .lock()
                .map_err(|_| Error::Storage("store lock poisoned; restart and inspect"))?;
            let tx = db(conn.transaction())?;
            let PinnedPaths { root, cwd } = &self.paths;
            db(tx.execute(
                "UPDATE temp.sandbox_layout_users SET users=users-1 WHERE path IN (?1,?2)",
                params![root, cwd],
            ))?;
            db(tx.execute(
                "DELETE FROM temp.sandbox_layout_users WHERE path IN (?1,?2) AND users=0",
                params![root, cwd],
            ))?;
            db(tx.commit())
        };
        let _ = release();
    }
}

#[cfg(unix)]
pub(super) fn require_unused_in(conn: &Connection, root: &str, cwd: &str) -> Result<()> {
    let root = super::lexical_layout_path(root);
    let cwd = super::lexical_layout_path(cwd);
    let mut pins = db(conn.prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM temp.sandbox_layout_users WHERE path IN (?1,?2))",
    ))?;
    let busy: bool = db(pins.query_row(params![root.as_ref(), cwd.as_ref()], |row| row.get(0)))?;
    if busy {
        return Err(Error::Conflict("Sandbox layout still has native workers"));
    }
    Ok(())
}

#[cfg(not(unix))]
pub(super) fn require_unused_in(conn: &Connection, root: &str, cwd: &str) -> Result<()> {
    // Retain platform Path equality where the temp keys use raw paths.
    let (root, cwd) = (Path::new(root), Path::new(cwd));
    let mut pins = db(conn.prepare_cached("SELECT path FROM temp.sandbox_layout_users"))?;
    let mut rows = db(pins.query([]))?;
    while let Some(row) = db(rows.next())? {
        let path = db(row.get_ref(0))?
            .as_str()
            .map_err(|_| Error::Storage("invalid stored layout pin"))?;
        if super::matches_layout_path(root, cwd, path) {
            return Err(Error::Conflict("Sandbox layout still has native workers"));
        }
    }
    Ok(())
}
