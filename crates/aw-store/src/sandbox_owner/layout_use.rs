//! Live local layout users. The original Store connection serializes
//! admission with structural changes.

use super::open_binding_in;
use crate::{
    agent_owner::{self, AgentKey},
    db, Error, Result, SessionStore, StoreMode,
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
    root: String,
    cwd: String,
    release_on_drop: bool,
}

pub(crate) fn ambient_paths_in(conn: &Connection, agent: AgentKey<'_>) -> Result<(String, String)> {
    open_binding_in(conn, agent)?;
    agent_owner::require_future_admission(conn, agent)?;
    backing_paths_in(conn, agent.session)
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

pub(super) fn pin_in(conn: &Connection, root: &str, cwd: &str) -> Result<()> {
    let mut pin = db(conn.prepare_cached(
        "INSERT INTO temp.sandbox_layout_users(path,users) VALUES(?1,1)
         ON CONFLICT(path) DO UPDATE SET users=users+1",
    ))?;
    db(pin.execute([root]))?;
    if cwd != root {
        db(pin.execute([cwd]))?;
    }
    Ok(())
}

impl SandboxLayoutUse {
    pub(super) fn new(
        store: SessionStore,
        root: String,
        cwd: String,
        release_on_drop: bool,
    ) -> Self {
        Self {
            store,
            root,
            cwd,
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
        let agent = AgentKey::new(binding.session_id(), binding.branch_id());
        self.hold_ambient_sandbox_layout(agent, tool_root, |tx| {
            if agent_owner::canonical_ref(tx, agent)? != binding.canonical_ref() {
                return Err(Error::Denied("native layout Agent binding changed"));
            }
            Ok(())
        })
    }

    pub(crate) fn hold_ambient_sandbox_layout(
        &self,
        agent: AgentKey<'_>,
        tool_root: &Path,
        authorize: impl FnOnce(&Connection) -> Result<()>,
    ) -> Result<SandboxLayoutUse> {
        if self.inner.mode == StoreMode::TrustedLocalDirect {
            return Err(Error::Denied(
                "native layout custody requires a single Store owner",
            ));
        }
        // Main DB is read-only here; only the exclusive owner's temp table changes.
        let mut conn = self.coordination_connection()?;
        crate::coordination::validate_ordinary_access(&conn)?;
        let tx = db(conn.transaction())?;
        authorize(&tx)?;
        let (root, cwd) = ambient_paths_in(&tx, agent)?;
        // Path equality handles lexical separators (e.g. a delegated
        // worktree's trailing slash), without resolving physical aliases.
        if tool_root != Path::new(&root) {
            return Err(Error::Denied(
                "native Tool root differs from its Store layout",
            ));
        }
        pin_in(&tx, &root, &cwd)?;
        db(tx.commit())?;
        Ok(SandboxLayoutUse::new(self.clone(), root, cwd, true))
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
            db(tx.execute(
                "UPDATE temp.sandbox_layout_users SET users=users-1 WHERE path IN (?1,?2)",
                params![self.root, self.cwd],
            ))?;
            db(tx.execute(
                "DELETE FROM temp.sandbox_layout_users WHERE path IN (?1,?2) AND users=0",
                params![self.root, self.cwd],
            ))?;
            db(tx.commit())
        };
        let _ = release();
    }
}

pub(super) fn require_unused_in(conn: &Connection, root: &Path, cwd: &Path) -> Result<()> {
    // The temp table contains the live pins themselves, not their Session history.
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
