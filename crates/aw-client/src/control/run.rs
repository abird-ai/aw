//! One keyed submission and bounded reads of its original Queue and Turn.
use super::BoundAgent;
use crate::{Error, Result};
use aw_control::{
    AgentRef, HarnessSelection, InputSubmission, JobLookup, JobSnapshot, JobSnapshotValue, Method,
    OperationKey, OperationRef, OperationView, QueueState, MAX_JOB_WAIT_MS,
};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};

/// Local observation budget. One operation lookup or exact Turn read spends one read.
/// The default allows 40 reads at 250 ms intervals. Time spent in transport
/// is additional and is bounded per exchange.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunWait {
    /// Maximum reads after sending, or including the initial lookup when resuming.
    pub max_reads: u8,
    /// Delay between consecutive Queue lookups, up to 30 seconds. Zero takes one
    /// immediate lookup. A confirmed Turn can still be read with the remaining budget.
    pub poll_interval_ms: u32,
}

impl Default for RunWait {
    fn default() -> Self {
        Self {
            max_reads: 40,
            poll_interval_ms: 250,
        }
    }
}

impl RunWait {
    fn validate(self) -> Result<()> {
        if self.poll_interval_ms > MAX_JOB_WAIT_MS {
            return Err(Error::Protocol(
                "run poll interval exceeds 30000 milliseconds",
            ));
        }
        Ok(())
    }
}

/// The latest observed facts about a direct send or a child's initial Input. Queue settlement and Turn outcome
/// are distinct. The exact Turn observation retains its original status, attachment,
/// reconciliation flags and bounded result.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct AgentRun {
    /// Canonical target that received the Input. It can differ from the connection origin.
    pub agent_ref: AgentRef,
    /// Retain this ref to resume against the same host, principal and origin.
    pub operation_ref: OperationRef,
    /// Original Queue receipt. A claimed or accepted coordinate is still provisional.
    pub submission: InputSubmission,
    /// Present after an exact Turn read. Its observation can itself be absent.
    pub turn: Option<JobLookup>,
    /// Admission-time selection from the same authorized Turn snapshot, when read.
    pub admitted_harness: Option<HarnessSelection>,
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> BoundAgent<'_, R, W> {
    /// Submit once with the caller's key and follow the original Input within `wait`.
    /// A positive budget requires Turn observation for this target. A zero budget
    /// returns the send receipt immediately. Save the key and connection origin
    /// before submitting to recover a lost reply through [`Self::resume_run`].
    /// A later read error retains the acknowledged receipt in
    /// [`Error::RunObservation`]. Dropping observation leaves admitted work with its owner.
    ///
    /// ```no_run
    /// use aw_client::{contracts::{AgentRef, OperationKey}, AgentRun, Error,
    ///                 RunWait, StdioClient};
    /// use tokio::io::{AsyncRead, AsyncWrite};
    ///
    /// async fn review<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    ///     client: &mut StdioClient<R, W>, reattached: &mut StdioClient<R, W>,
    ///     target: &AgentRef, key: OperationKey,
    /// ) -> aw_client::Result<Option<AgentRun>> {
    ///     let operation = client.operation_ref(&key);
    ///     // Persist the operation and target before submitting if recovery must survive a restart.
    ///     let wait = RunWait::default();
    ///     match client.agent(target).run("Review this change", &operation.operation_key, wait).await {
    ///         Ok(run) => Ok(Some(run)),
    ///         Err(Error::Io(_) | Error::Closed | Error::Timeout) => {
    ///             // The application authenticated this second connection to the same host and caller.
    ///             reattached.agent(target).resume_run(&operation, wait).await
    ///         }
    ///         Err(error) => Err(error),
    ///     }
    /// }
    /// ```
    pub async fn run(
        &mut self,
        text: impl Into<String>,
        key: &OperationKey,
        wait: RunWait,
    ) -> Result<AgentRun> {
        wait.validate()?;
        let capabilities = &self.client.description().capabilities;
        if wait.max_reads > 0
            && (!capabilities.supports(Method::OperationsGet) || !self.can_observe_run_turn())
        {
            return Err(Error::Protocol("owner lacks run observation capabilities"));
        }
        let operation_ref = self.client.operation_ref(key);
        let submission = self.send(text, key.clone()).await?;
        self.observe_run(operation_ref, (Method::AgentsSend, submission), wait, false)
            .await
    }

    /// Observe an earlier send or the initial Input of this Agent's creation using its
    /// original operation ref. Requires at least one read. Returns `None` when
    /// the lookup has no visible submission (including a taskless creation). A keyed
    /// child Turn attachment can observe its admitted Turn while the Input is still accepted.
    pub async fn resume_run(
        &mut self,
        operation_ref: &OperationRef,
        mut wait: RunWait,
    ) -> Result<Option<AgentRun>> {
        wait.validate()?;
        wait.max_reads = wait.max_reads.checked_sub(1).ok_or(Error::Protocol(
            "resuming a run requires an operation lookup",
        ))?;
        let Some(submission) = self.lookup_submission(operation_ref).await? else {
            return Ok(None);
        };
        self.observe_run(operation_ref.clone(), submission, wait, true)
            .await
            .map(Some)
    }

    fn can_observe_run_turn(&self) -> bool {
        let description = self.client.description();
        description.capabilities.supports(Method::JobsGet)
            && self
                .client
                .greeting
                .jobs_turn_observation
                .is_none_or(|enabled| enabled && self.reference == &description.origin_agent_ref)
    }

    async fn lookup_submission(
        &mut self,
        operation: &OperationRef,
    ) -> Result<Option<(Method, InputSubmission)>> {
        let Some(receipt) = self.client.operation_receipt(operation).await? else {
            return Ok(None);
        };
        match receipt.value {
            Some(OperationView::AgentsSend(send)) if &send.agent_ref == self.reference => {
                Ok(Some((Method::AgentsSend, send.receipt)))
            }
            Some(OperationView::AgentsCreate(create)) => match create.agent_ref.as_ref() {
                Some(target) if target == self.reference => Ok(create
                    .initial_input
                    .map(|input| (Method::AgentsCreate, input))),
                None => Ok(None),
                _ => Err(Error::Protocol("creation belongs to a different Agent")),
            },
            _ => Err(Error::Protocol(
                "operation is not an Input for the selected Agent",
            )),
        }
    }

    async fn observe_run(
        &mut self,
        operation_ref: OperationRef,
        (method, submission): (Method, InputSubmission),
        wait: RunWait,
        just_polled: bool,
    ) -> Result<AgentRun> {
        let mut run = AgentRun {
            agent_ref: self.reference.clone(),
            operation_ref,
            submission,
            turn: None,
            admitted_harness: None,
        };
        if let Err(source) = self.read_outcome(&mut run, method, wait, just_polled).await {
            return Err(Error::RunObservation {
                run: Box::new(run),
                source: Box::new(source),
            });
        }
        Ok(run)
    }

    fn observable_turn(
        &self,
        method: Method,
        run: &AgentRun,
    ) -> Result<Option<aw_control::TurnRef>> {
        if let Some(selected) = self.client.child_turn_input.as_ref().filter(|selected| {
            selected.method == method && selected.key == run.operation_ref.operation_key
        }) {
            if selected.request_id != run.submission.request_id {
                return Err(Error::Protocol("original submission identity changed"));
            }
            return self
                .client
                .confirm_child_turn(self.reference, &run.submission)
                .cloned()
                .map(Some);
        }
        let Some(turn) = run
            .submission
            .settled_turn(self.reference)
            .map_err(|_| Error::Protocol("invalid original Turn allocation"))?
        else {
            return Ok(None);
        };
        // An already-upgraded stdio stream can offer a settled initial Turn without the key.
        let selected_creation = self.client.child_turn_input.is_none()
            && method == Method::AgentsCreate
            && self.client.selected_child_turn() == Some(&turn);
        if !selected_creation && !self.can_observe_run_turn() {
            return Err(Error::Protocol("owner cannot observe this Agent's Turns"));
        }
        Ok(Some(turn))
    }

    async fn read_outcome(
        &mut self,
        run: &mut AgentRun,
        method: Method,
        wait: RunWait,
        mut just_polled: bool,
    ) -> Result<()> {
        for _ in 0..wait.max_reads {
            if let Some(reference) = self.observable_turn(method, run)? {
                let snapshot = self.client.jobs_get(reference).await?;
                let JobSnapshot::Snapshot {
                    value:
                        JobSnapshotValue::Turn {
                            job,
                            admitted_harness,
                            ..
                        },
                    ..
                } = snapshot
                else {
                    return Err(Error::Protocol("expected an exact Turn snapshot"));
                };
                run.turn = Some(job);
                run.admitted_harness = Some(admitted_harness);
                break;
            }
            if matches!(
                run.submission.state,
                QueueState::Deleted | QueueState::Inspected
            ) {
                break;
            }
            if just_polled {
                if wait.poll_interval_ms == 0 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(u64::from(wait.poll_interval_ms))).await;
            }
            let (observed_method, latest) = self
                .lookup_submission(&run.operation_ref)
                .await?
                .ok_or(Error::Protocol("original submission is no longer visible"))?;
            if observed_method != method || latest.request_id != run.submission.request_id {
                return Err(Error::Protocol("original submission identity changed"));
            }
            run.submission = latest;
            just_polled = true;
        }
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::StdioClient;
    use aw_control::{SystemDescription, TurnRef};

    #[test]
    fn selected_child_requires_its_original_input() {
        let origin = AgentRef::new("/d:local/i:alice/p:repo/a:main").unwrap();
        let child = AgentRef::new("/d:local/i:alice/p:repo/a:child").unwrap();
        let turn = child.turn_ref(7.into()).unwrap();
        let key = OperationKey::new("initial-input").unwrap();
        let mut client = StdioClient::<tokio::io::Empty, tokio::io::Sink> {
            transport: None,
            description: SystemDescription::baseline(origin.clone()),
            greeting: serde_json::from_value(serde_json::json!({
                "jobs_child_turn": turn, "jobs_turn_observation": false
            }))
            .unwrap(),
            child_turn_input: None,
            next_id: 2,
        };
        let mut run = AgentRun {
            agent_ref: child.clone(),
            operation_ref: client.operation_ref(&key),
            submission: InputSubmission {
                request_id: "queue-entry".into(),
                state: QueueState::Accepted,
                revision: 3.into(),
                turn_id: Some(7.into()),
            },
            turn: None,
            admitted_harness: None,
        };
        client
            .bind_child_input(Method::AgentsCreate, &key, &child, &run.submission)
            .unwrap();
        let agent = client.agent(&child);
        let selected = |run: &AgentRun| -> Result<Option<TurnRef>> {
            agent.observable_turn(Method::AgentsCreate, run)
        };
        assert_eq!(selected(&run).unwrap().as_ref(), Some(&turn));
        assert_eq!(
            agent.observable_turn(Method::AgentsSend, &run).unwrap(),
            None
        );
        run.operation_ref.operation_key = OperationKey::new("other-input").unwrap();
        assert_eq!(selected(&run).unwrap(), None);
        run.operation_ref.operation_key = key;
        run.submission.request_id = "other-queue-entry".into();
        assert!(selected(&run).is_err());
        run.submission.request_id = "queue-entry".into();
        run.submission.turn_id = Some(8.into());
        assert!(selected(&run).is_err());
        run.submission.turn_id = Some(7.into());
        for state in [
            QueueState::Claimed,
            QueueState::Inspected,
            QueueState::Deleted,
        ] {
            run.submission.state = state;
            assert!(selected(&run).is_err());
        }
        run.submission.state = QueueState::Settled;
        assert_eq!(selected(&run).unwrap().as_ref(), Some(&turn));
        assert!(client.confirm_child_turn(&origin, &run.submission).is_err());
    }
}
