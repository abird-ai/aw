//! One foreground drive, one exact local Files reader. No authority enters
//! the observer or the projection, and no contents enter the history.
use super::{Host, Projection, Snapshot};
use crate::workspace::files::{root_id, Access, Identity};
use aw::file_activity::Activity;
use aw_agent_core::{InvocationScope, PrincipalId};
use aw_tools_adapter::native_filesystem::{observe_files, FileCall};
use std::{
    future::Future,
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Selection {
    actor: PrincipalId,
    store: Option<String>,
    scope: Option<InvocationScope>,
    root: PathBuf,
    root_id: (u64, u64),
}

impl Selection {
    fn matches(&self, s: &Snapshot) -> bool {
        s.actor == self.actor.as_str()
            && s.execution_site == "local"
            && s.agent_root.as_ref() == Some(&self.root)
            && s.agent_root_id == Some(self.root_id)
            && match &self.scope {
                Some(scope) => {
                    s.store_id == self.store
                        && s.session.as_deref() == Some(&scope.session_id)
                        && s.branch_id.as_deref() == Some(&scope.branch_id)
                }
                None => s.session.is_none() && s.branch_id.is_none(),
            }
    }

    fn accepts(&self, call: &FileCall) -> bool {
        self.actor == call.actor && self.scope == call.scope && self.root_id == call.root_id
    }
}

#[derive(Debug)]
pub(in crate::workspace) struct History {
    binding: Identity,
    selection: Selection,
    activity: Activity,
}

impl History {
    pub(in crate::workspace) fn visible(&self, s: &Snapshot, access: &Access) -> Option<&Activity> {
        (self.binding.matches(access) && self.selection.matches(s)).then_some(&self.activity)
    }

    /// Explicit human check, off the UI thread. Never reopen a root by name
    /// to read it, or read paths known only from listings or tool arguments.
    pub(in crate::workspace) fn inspect_edits(
        &self,
        access: &Access,
        selected: Option<usize>,
        active: impl Fn() -> bool,
    ) -> Option<aw_tools_adapter::browse::InspectedPaths> {
        let (root, files) = access.local_files()?;
        let valid = || active() && self.binding.matches(access);
        let current = || valid() && root_id(root) == Some(self.selection.root_id);
        if !current() {
            return None;
        }
        // Give the selected edit the first slot in the same read budget.
        // The ordinal belongs to this history, including read-only paths.
        let first = selected
            .and_then(|index| self.activity.paths().nth(index))
            .map(|(path, _)| path)
            .filter(|path| self.activity.edit(path).is_some());
        let remaining = self
            .activity
            .edited_paths()
            .filter(|&path| Some(path) != first);
        let paths = first.into_iter().chain(remaining);
        let checked = files.inspect_paths(paths.map(|path| (path, true)), valid);
        current().then_some(checked)
    }
}

pub(super) struct Capture {
    access: Access,
    selection: Selection,
    turn: u64,
    activity: Arc<Mutex<Activity>>,
}

impl Capture {
    pub(super) fn new(host: &Host, view: &Projection, access: Access) -> Option<Self> {
        let (root, files) = access.local_files()?;
        if host.tools.execution_site != "local" || host.tools.root.canonicalize().ok()? != root {
            return None;
        }
        let physical = files.root_identity().ok()?;
        if root_id(root)? != physical {
            return None;
        }
        let agent = host.agent.as_ref()?;
        let scope = agent.journal_scope().ok()?;
        let store = match (&host.persistent, &scope) {
            (Some(saved), Some(scope)) if saved.handle.session_id() == scope.session_id => {
                if saved.actor != *agent.actor()
                    || saved
                        .store
                        .session(&saved.actor, &scope.session_id)
                        .ok()?
                        .imported
                {
                    return None;
                }
                Some(saved.store.store_id().ok()?)
            }
            (None, None) => None,
            _ => return None,
        };
        let selection = Selection {
            actor: agent.actor().clone(),
            store,
            scope,
            root: root.to_owned(),
            root_id: physical,
        };
        let activity = view
            .data
            .lock()
            .ok()?
            .file_activity
            .as_ref()
            .filter(|history| history.selection == selection && history.binding.matches(&access))
            .map(|history| history.activity.clone())
            .unwrap_or_default();
        Some(Self {
            access,
            selection,
            turn: agent.next_turn_id(),
            activity: Arc::new(Mutex::new(activity)),
        })
    }

    pub(super) async fn drive<F: Future>(capture: Option<&Self>, run: F) -> F::Output {
        let Some(capture) = capture else {
            return run.await;
        };
        let selection = capture.selection.clone();
        let turn = capture.turn;
        let activity = capture.activity.clone();
        observe_files(
            Arc::new(move |ctx, fact| {
                if ctx.turn_id == turn && selection.accepts(&ctx) {
                    if let Ok(mut files) = activity.lock() {
                        files.record(turn, ctx.call_id, ctx.node, fact);
                    }
                }
            }),
            run,
        )
        .await
    }

    pub(super) fn finish(self) -> Option<Arc<History>> {
        let (root, files) = self.access.local_files()?;
        let mut activity = std::mem::take(&mut *self.activity.lock().ok()?);
        // Check visibility on the owner thread, never in the paint loop.
        activity.retain_public(|path| self.access.is_valid() && files.public_path(path));
        if !self.access.is_valid() || root_id(root)? != self.selection.root_id {
            return None;
        }
        Some(Arc::new(History {
            binding: self.access.identity(),
            selection: self.selection,
            activity,
        }))
    }
}
