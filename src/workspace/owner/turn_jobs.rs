//! A single bounded metadata check, serialized with the native owner.
//! Only the owner passes opaque Turn continuations back to Control.
//! No output, delivery credit or control handle enters the view.
use super::{Host, Projection, Snapshot, Turn};
use aw_control::{
    Call, FiniteJobView, JobListPage, JobSnapshot, JobSnapshotValue, ListChildrenRequest, Outcome,
    Request, RequestId, ResultValue, TurnRef,
};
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
    pub jobs: Vec<FiniteJobView>,
    next: Option<String>,
}

impl Page {
    pub fn new(jobs: Vec<FiniteJobView>, next: Option<String>) -> Self {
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
        if !self.current(snapshot) {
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
        if host.tools.execution_site != "local"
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
                || s.state_pending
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
        let turn = TurnRef::new(format!("{}/t:{id}", binding.canonical_ref())).ok()?;
        let control = control
            .clone()
            .with_request_limits(
                aw::CancellationToken::new(),
                self.deadline,
                Arc::new(|| Ok(())),
            )
            .ok()?;
        let read = |call| {
            let request = Request::new(RequestId::new("activity").ok()?, call, None).ok()?;
            match control.dispatch(request).outcome {
                Outcome::Result(result) => Some(result),
                _ => None,
            }
        };
        let ResultValue::JobsList(JobListPage::Children(page)) =
            read(Call::JobsList(ListChildrenRequest {
                turn,
                cursor: self.after.clone(),
                limit: 8,
            }))?
        else {
            return None;
        };
        let mut jobs = Vec::with_capacity(page.children.len());
        for child in page.children {
            let ResultValue::JobsGet(JobSnapshot::Snapshot {
                value: JobSnapshotValue::Finite { job },
                ..
            }) = read(Call::JobsGet(child.into()))?
            else {
                return None;
            };
            jobs.push(job);
        }
        Some(Page::new(jobs, page.next_cursor))
    }
}
