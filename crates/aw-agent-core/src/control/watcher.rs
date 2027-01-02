//! In-process observation for the authenticated Session holder. A wake is a
//! reason to refresh, never a durable event, authority or a delivery receipt.
use super::*;
use std::sync::Weak;
use tokio::sync::broadcast::{self, error::RecvError};

#[derive(Clone, Debug)]
pub struct Cursor {
    session: Weak<()>,
    revision: u64,
    last: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub pending: usize,
    pub held: bool,
    pub active: Option<u64>,
    pub uncertain: bool,
    pub last: Option<(u64, crate::Outcome)>,
}

pub enum Update {
    Snapshot(Snapshot),
    Model {
        turn: u64,
        attempt: u32,
    },
    Tool {
        turn: u64,
        finished: bool,
    },
    Preview {
        turn: u64,
        text: String,
    },
    /// No replay is implied. Return to the owner for a fresh view.
    Gap,
}

pub struct Watch {
    owner: AgentSessionController,
    cursor: Cursor,
    last: Option<(u64, crate::Outcome)>,
    wakes: watch::Receiver<u64>,
    events: broadcast::Receiver<AgentEvent>,
    previews: bool,
    next: Option<Update>,
    ended: bool,
}

impl Watch {
    pub(super) fn new(
        agent: &mut Agent,
        owner: &AgentSessionController,
        session: Weak<()>,
    ) -> Result<Self> {
        let events = agent.subscribe();
        let wakes = owner.wake.subscribe();
        let last = agent.turns().last().map(|t| (t.id, t.outcome));
        let mut watch = Self {
            owner: owner.clone(),
            last,
            cursor: Cursor {
                session,
                revision: 0,
                last: last.map(|t| t.0),
            },
            wakes,
            events,
            previews: false,
            next: None,
            ended: false,
        };
        watch.next = Some(Update::Snapshot(watch.snapshot()?));
        Ok(watch)
    }

    pub fn cursor(&self) -> Cursor {
        self.cursor.clone()
    }

    /// Only the current cut is recoverable here. Use the Host Event owner
    /// for durable paging; don't synthesize missed events from a counter.
    pub fn after(mut self, cursor: &Cursor) -> Self {
        if !cursor.session.ptr_eq(&self.cursor.session)
            || cursor.revision != self.cursor.revision
            || cursor.last != self.cursor.last
        {
            self.next = Some(Update::Gap);
        }
        self
    }

    pub fn previews(mut self, enabled: bool) -> Self {
        self.previews = enabled;
        self
    }

    fn snapshot(&mut self) -> Result<Snapshot> {
        self.cursor.revision = *self.wakes.borrow_and_update();
        self.cursor.last = self.last.map(|t| t.0);
        let c = &self.owner;
        c.with_runtime(|r| r.observation(&c.principal, c.actor, c.writer_epoch, self.last))
    }

    fn project(&mut self, event: AgentEvent) -> Result<Option<Update>> {
        let update = match event {
            AgentEvent::Finished { turn } => {
                self.last = Some((turn.id, turn.outcome));
                Update::Snapshot(self.snapshot()?)
            }
            AgentEvent::Delta { turn_id, text } if self.previews => Update::Preview {
                turn: turn_id,
                text,
            },
            AgentEvent::Delta { .. } => return Ok(None),
            AgentEvent::ToolStarted { turn_id, .. } => Update::Tool {
                turn: turn_id,
                finished: false,
            },
            AgentEvent::ToolFinished { turn_id, .. } => Update::Tool {
                turn: turn_id,
                finished: true,
            },
            AgentEvent::InvocationFinished { turn_id, record } => Update::Model {
                turn: turn_id,
                attempt: record.ordinal,
            },
            AgentEvent::Started { .. } | AgentEvent::Rejected { .. } => {
                Update::Snapshot(self.snapshot()?)
            }
        };
        Ok(Some(update))
    }

    pub async fn next(&mut self) -> Result<Option<Update>> {
        if self.ended {
            return Ok(None);
        }
        let update = if let Some(update) = self.next.take() {
            update
        } else {
            loop {
                tokio::select! {
                    changed = self.wakes.changed() => {
                        if changed.is_err() { return Ok(None); }
                        break Update::Snapshot(self.snapshot()?);
                    }
                    event = self.events.recv() => {
                        match event {
                            Err(RecvError::Lagged(_)) => break Update::Gap,
                            Err(RecvError::Closed) => return Ok(None),
                            Ok(event) => if let Some(update) = self.project(event)? {
                                break update;
                            }
                        }
                    }
                }
            }
        };
        self.ended = true;
        let Some(_session) = self.cursor.session.upgrade() else {
            return Ok(None);
        };
        self.owner.verify_current_binding()?;
        self.ended = matches!(update, Update::Gap);
        Ok(Some(update))
    }
}
