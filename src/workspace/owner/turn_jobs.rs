//! A single bounded metadata check, serialized with the native owner.
//! Only the owner passes opaque Turn continuations back to Control.
//! No output, delivery credit or control handle enters the view.
use super::{Host, Projection, Snapshot, Turn};
use aw_control::{
    AgentRef, Call, JobListPage, ListChildrenRequest, Outcome, Request, RequestId, ResultValue,
    TurnRef,
};
pub use aw_tools_adapter::finite_job_get::WorkspaceJob as Job;
use std::{
    sync::{Arc, OnceLock, Weak},
    time::Duration,
};
use tokio::time::Instant;

pub struct Check {
    history: Weak<Vec<Turn>>,
    pub index: usize,
    after: Option<String>,
    deadline: Instant,
    pub page: OnceLock<Option<Page>>,
}

pub struct Page {
    pub jobs: Vec<Job>,
    next: Option<String>,
}

impl Page {
    pub fn new(jobs: Vec<Job>, next: Option<String>) -> Self {
        Self { jobs, next }
    }
}

impl Check {
    pub fn new(snapshot: &Snapshot, index: usize) -> Self {
        Self {
            history: Arc::downgrade(&snapshot.turns),
            index,
            after: None,
            deadline: Instant::now() + Duration::from_secs(5),
            page: OnceLock::new(),
        }
    }

    pub fn current(&self, snapshot: &Snapshot) -> bool {
        self.history.ptr_eq(&Arc::downgrade(&snapshot.turns))
    }

    pub fn continued(&self) -> bool {
        self.after.is_some()
    }

    fn continuation(&self) -> Option<&str> {
        self.page.get()?.as_ref()?.next.as_deref()
    }

    pub fn has_next(&self) -> bool {
        self.continuation().is_some()
    }

    pub fn next(&self, snapshot: &Snapshot) -> Option<Self> {
        if !self.current(snapshot) || snapshot.check_owner_idle().is_err() {
            return None;
        }
        // One explicit request, not an accumulating chain of previous pages.
        Some(Self {
            after: Some(self.continuation()?.to_owned()),
            ..Self::new(snapshot, self.index)
        })
    }

    pub(super) fn run(&self, host: &Host, view: &Projection) {
        self.page.get_or_init(|| self.read(host, view));
    }

    fn read(&self, host: &Host, view: &Projection) -> Option<Page> {
        let agent = host.agent.as_ref()?;
        let binding = agent.execution_binding()?;
        let saved = host.persistent.as_ref()?;
        let control = host.control_port.as_deref()?;
        let router = &host.agent_create_owner.as_ref()?.router;
        let owner = host.agent_jobs_owner.as_ref()?;
        if host.tools.execution_site != "local"
            || !router.matches_owner(&saved.store, &saved.actor)
            || !control.is_bound_to(&saved.store, &saved.actor, binding.canonical_ref())
            || agent.actor() != &saved.actor
            || saved.handle.session_id() != binding.session_id()
        {
            return None;
        }
        let store = saved.store.store_id().ok()?;
        let id = {
            let s = view.data.lock().ok()?;
            let turn = s.turns.get(self.index)?;
            if !self.current(&s)
                || s.check_owner_idle().is_err()
                || s.execution_site != "local"
                || s.store_id.as_deref() != Some(store.as_str())
                || s.session.as_deref() != Some(binding.session_id())
                || s.branch_id.as_deref() != Some(binding.branch_id())
                || s.actor != saved.actor.as_str()
                || turn.actor.as_ref() != Some(&saved.actor)
            {
                return None;
            }
            turn.id
        };
        let origin = AgentRef::new(binding.canonical_ref()).ok()?;
        let turn = TurnRef::new(format!("{origin}/t:{id}")).ok()?;
        let control = control
            .clone()
            .with_request_limits(
                aw::CancellationToken::new(),
                self.deadline,
                Arc::new(|| Ok(())),
            )
            .ok()?;
        let request = Request::new(
            RequestId::new("activity").ok()?,
            Call::JobsList(ListChildrenRequest {
                turn,
                cursor: self.after.clone(),
                limit: 8,
            }),
            None,
        )
        .ok()?;
        let Outcome::Result(ResultValue::JobsList(JobListPage::Children(page))) =
            control.dispatch(request).outcome
        else {
            return None;
        };
        // Same publisher and Store proof as jobs.get. Keep the native node
        // metadata beside its root, not in the portable snapshot or history.
        let mut jobs = Vec::with_capacity(page.children.len());
        for child in page.children {
            jobs.push(
                router
                    .inspect_workspace_job(owner, &origin, &child, self.deadline)
                    .ok()?,
            );
        }
        Some(Page::new(jobs, page.next_cursor))
    }
}
