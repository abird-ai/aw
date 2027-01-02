//! Conditional snapshots over original Agent/Turn owners; no consuming cursor.
//! A cursor is an equality validator, never authority or a gap-free event position.

use crate::{
    agent_host, context, db, host_operation, store_scope::StoreScope, turn_observation,
    AgentSnapshot, AgentTurnView, Error, PrincipalId, Result, SessionStore,
};
use serde::Serialize;
use sha2::{Digest, Sha256};

mod activity;
use activity::queue_visible;

pub const MAX_OBSERVATION_WAIT_MS: u64 = 30_000;
pub const OBSERVATION_CURSOR_BYTES: usize = 199;

/// Selects the authorized Turn projection before storage reads and versioning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapshotContent {
    Full,
    Status,
}

/// Keys in the original caller and parent origin for one child's original Input.
#[derive(Clone, Copy)]
pub struct ChildTurnKeys<'a> {
    pub creation: &'a aw_control::OperationKey,
    /// Omission selects the constructor's initial Input.
    pub send: Option<&'a aw_control::OperationKey>,
}

/// Original parent publication restricting an observation to one child Agent or Turn.
#[derive(Clone, Copy)]
pub enum ChildObservation<'a> {
    Agent(&'a aw_control::OperationKey),
    Turn(ChildTurnKeys<'a>),
}

/// Authenticated observer, optionally restricted to a published child or one of its original Inputs.
#[derive(Clone, Copy)]
pub struct ObservationCaller<'a> {
    principal: &'a PrincipalId,
    child: Option<ChildObservation<'a>>,
}

impl<'a> ObservationCaller<'a> {
    pub fn new(
        principal: &'a PrincipalId,
        creation_key: Option<&'a aw_control::OperationKey>,
    ) -> Self {
        Self::with_child(
            principal,
            creation_key.map(|creation| ChildTurnKeys {
                creation,
                send: None,
            }),
        )
    }

    pub fn with_child(principal: &'a PrincipalId, child: Option<ChildTurnKeys<'a>>) -> Self {
        Self::with_selection(principal, child.map(ChildObservation::Turn))
    }

    pub fn with_selection(principal: &'a PrincipalId, child: Option<ChildObservation<'a>>) -> Self {
        Self { principal, child }
    }
}

impl<'a> From<&'a PrincipalId> for ObservationCaller<'a> {
    fn from(principal: &'a PrincipalId) -> Self {
        Self::new(principal, None)
    }
}

#[allow(
    clippy::large_enum_variant,
    reason = "one bounded snapshot per read, with its public Agent value held inline"
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObservationValue {
    Agent {
        agent: AgentSnapshot,
        activity: Option<aw_control::AgentJobActivity>,
        selected_harness: aw_control::HarnessSelection,
    },
    Turn {
        execution_ref: String,
        observation: Option<AgentTurnView>,
        activity: Option<aw_control::TurnJobActivity>,
        admitted_harness: aw_control::HarnessSelection,
    },
    Source(aw_control::SourceJobView),
}

// One bounded native snapshot per call; keep it inline without an extra heap allocation.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObservationOutcome<T = ObservationValue> {
    Snapshot { cursor: String, value: T },
    Unchanged { cursor: String },
    Stale,
}

fn digest(domain: &[u8], value: &impl Serialize) -> Result<String> {
    let encoded = serde_json::to_vec(value)
        .map_err(|_| Error::Protocol("cannot encode observation equality projection"))?;
    let mut hash = Sha256::new();
    hash.update(domain);
    hash.update(encoded);
    Ok(format!("{:x}", hash.finalize()))
}

fn cursor_parts(cursor: &str) -> Result<(&str, &str, &str)> {
    let invalid = || Error::Protocol("invalid job snapshot version");
    let mut parts = cursor.strip_prefix("job1.").ok_or_else(invalid)?.split('.');
    let scope = parts.next().ok_or_else(invalid)?;
    let value = parts.next().ok_or_else(invalid)?;
    let field_authority = parts.next().ok_or_else(invalid)?;
    if cursor.len() != OBSERVATION_CURSOR_BYTES
        || parts.next().is_some()
        || [scope, value, field_authority].iter().any(|part| {
            part.len() != 64
                || !part
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
    {
        return Err(invalid());
    }
    Ok((scope, value, field_authority))
}

impl<T> ObservationOutcome<T> {
    fn compare(
        scope_digest: &str,
        snapshot_digest: &str,
        field_authority: &str,
        after: Option<&str>,
        value: T,
    ) -> Result<Self> {
        let cursor = format!("job1.{scope_digest}.{snapshot_digest}.{field_authority}");
        Ok(match after.map(cursor_parts).transpose()? {
            Some((previous_scope, _, _)) if previous_scope != scope_digest => {
                ObservationOutcome::Stale
            }
            Some((_, previous_snapshot, previous_authority))
                if previous_snapshot == snapshot_digest
                    && previous_authority != field_authority =>
            {
                ObservationOutcome::Stale
            }
            Some((_, previous_snapshot, _)) if previous_snapshot == snapshot_digest => {
                ObservationOutcome::Unchanged { cursor }
            }
            _ => ObservationOutcome::Snapshot { cursor, value },
        })
    }
}

/// Compare an authorized finite manager observation with the original request.
/// An equality token carries no authority. Its scope binds the Store Turn proof
/// (including the live registration and both grants) to this specific Job.
pub fn finite_job_snapshot(
    proof: [u8; 32],
    job: aw_control::FiniteJobView,
    after: Option<&aw_control::JobVersion>,
) -> Result<aw_control::JobSnapshot> {
    let scope = digest(
        b"aw-finite-snapshot-scope-v1\0",
        &(proof, job.job_ref.as_str()),
    )?;
    let value = digest(b"aw-finite-snapshot-v1\0", &job)?;
    let version = |s: String| {
        aw_control::JobVersion::new(s).map_err(|_| Error::Protocol("invalid finite Job version"))
    };
    // Finite metadata has no independently disclosed harness selection.
    let no_harness = digest(b"aw-job-harness-authority-v1\0", &None::<[u8; 32]>)?;
    Ok(
        match ObservationOutcome::compare(
            &scope,
            &value,
            &no_harness,
            after.map(|v| v.as_str()),
            job,
        )? {
            ObservationOutcome::Snapshot { cursor, value } => aw_control::JobSnapshot::Snapshot {
                version: version(cursor)?,
                value: aw_control::JobSnapshotValue::Finite { job: value },
            },
            ObservationOutcome::Unchanged { cursor } => aw_control::JobSnapshot::Unchanged {
                version: version(cursor)?,
            },
            ObservationOutcome::Stale => aw_control::JobSnapshot::Stale,
        },
    )
}

#[derive(Default)]
struct Disclosure {
    node: Option<String>,
    harness_generation: Option<[u8; 32]>,
    file_binding: Option<[u8; 32]>,
    inherited_generation: Option<[u8; 32]>,
}

fn value_digest(value: &ObservationValue) -> Result<String> {
    match value {
        // Hash the established public AgentView projection, not native-only
        // history, provenance, Sandbox or timestamp fields.
        ObservationValue::Agent {
            agent,
            activity,
            selected_harness,
        } => digest(
            b"aw-observation-agent-v1\0",
            &(
                &agent.canonical_ref,
                &agent.title,
                agent.rev,
                agent.caller_permissions,
                agent.lifecycle,
                agent.admission,
                agent.active_turn,
                activity,
                selected_harness,
            ),
        ),
        ObservationValue::Turn {
            execution_ref,
            observation,
            activity,
            admitted_harness,
        } => digest(
            b"aw-observation-turn-v1\0",
            &(execution_ref, observation, activity, admitted_harness),
        ),
        ObservationValue::Source(job) => digest(b"aw-source-snapshot-v1\0", job),
    }
}

fn target_revision(
    connection: &rusqlite::Connection,
    authority: &turn_observation::ReadAuthority,
) -> Result<u64> {
    crate::agent_owner::revision(
        connection,
        crate::agent_owner::AgentKey::new(&authority.session, &authority.branch),
    )
}

/// Agent detail and Jobs share the same active-source and private Queue gates.
/// Only conditional Jobs reads need the active Turn's disclosure generation.
pub(crate) fn agent_with_activity_in(
    connection: &rusqlite::Connection,
    caller: &PrincipalId,
    agent_ref: &str,
    authority: &turn_observation::ReadAuthority,
) -> Result<(
    AgentSnapshot,
    Option<aw_control::AgentJobActivity>,
    Option<String>,
)> {
    use agent_host::ActiveTurn;
    let (agent, active) = agent_host::exact_snapshot_in(connection, caller, agent_ref, authority)?;
    let node = match active {
        ActiveTurn::Idle => None,
        ActiveTurn::Hidden => return Ok((agent, None, None)),
        ActiveTurn::Visible { node } => Some(node),
    };
    let activity = activity::agent_activity_in(connection, caller, authority, agent.lifecycle)?;
    Ok((agent, activity, node))
}

/// Recheck the exact fields carried by a captured Agent or Turn, not a newly
/// projected status or the current active Turn. Never load a result payload.
pub(crate) fn require_job_fields_in(
    c: &rusqlite::Connection,
    caller: &PrincipalId,
    authority: &turn_observation::ReadAuthority,
    visible_turn: Option<u64>,
    includes_work: bool,
) -> Result<Option<turn_observation::TurnMetadata>> {
    let turn = visible_turn
        .map(|turn| {
            turn_observation::metadata_in(c, caller, authority, turn)?
                .ok_or(Error::Denied("original visible Turn unavailable"))
        })
        .transpose()?;
    if includes_work && !queue_visible(c, caller, &authority.session)? {
        return Err(Error::Denied("original Agent activity unavailable"));
    }
    Ok(turn)
}

// One authorized projection for compact native status and versioned reads.
fn agent_or_turn_in(
    connection: &rusqlite::Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    agent_ref: &str,
    authority: &turn_observation::ReadAuthority,
    turn: Option<(&str, u64)>,
    content: SnapshotContent,
) -> Result<(ObservationValue, Disclosure)> {
    Ok(match turn {
        Some((canonical_ref, turn)) => {
            let (observation, node) = turn_observation::turn_in(
                connection,
                caller,
                authority,
                canonical_ref,
                turn,
                content,
            )?;
            let (activity, inherited_generation) = activity::turn_activity_in(
                connection,
                caller,
                authority,
                turn,
                observation.as_ref(),
            )?;
            let (admitted_harness, generation) = crate::harness_binding::job_harness_in(
                connection,
                caller,
                origin_ref,
                agent_ref,
                authority,
                Some(turn),
                observation.is_none(),
            )?;
            (
                ObservationValue::Turn {
                    execution_ref: canonical_ref.to_owned(),
                    observation,
                    activity,
                    admitted_harness,
                },
                Disclosure {
                    node,
                    inherited_generation,
                    harness_generation: generation,
                    ..Default::default()
                },
            )
        }
        None => {
            let (agent, activity, node) =
                agent_with_activity_in(connection, caller, agent_ref, authority)?;
            let (selected_harness, generation) = crate::harness_binding::job_harness_in(
                connection, caller, origin_ref, agent_ref, authority, None, false,
            )?;
            (
                ObservationValue::Agent {
                    agent,
                    activity,
                    selected_harness,
                },
                Disclosure {
                    node,
                    harness_generation: generation,
                    ..Default::default()
                },
            )
        }
    })
}

impl SessionStore {
    /// Recheck disclosure of a captured Store Job value for native presentation.
    /// Its original result, Queue counts and selection are not read again.
    pub fn require_host_job_view(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        value: &aw_control::JobSnapshotValue,
    ) -> Result<()> {
        use aw_control::{JobSnapshotValue, TurnJobActivity};

        self.read_agent_snapshot(|tx| match value {
            JobSnapshotValue::Agent {
                agent,
                activity,
                selected_harness,
            } => {
                let agent_ref = agent.agent_ref.as_str();
                let authority =
                    turn_observation::authorize_read_in(tx, caller, origin_ref, agent_ref)?;
                require_job_fields_in(
                    tx,
                    caller,
                    &authority,
                    agent.active_turn.map(|id| id.get()),
                    activity.is_some(),
                )?;
                crate::harness_binding::require_job_harness_view_in(
                    tx,
                    caller,
                    origin_ref,
                    agent_ref,
                    selected_harness,
                )
            }
            JobSnapshotValue::Turn {
                job,
                activity,
                admitted_harness,
            } => {
                let agent_ref = job.execution_ref.agent_ref();
                let turn_id = job.execution_ref.turn_id();
                let authority =
                    turn_observation::authorize_read_in(tx, caller, origin_ref, agent_ref)?;
                let turn = require_job_fields_in(
                    tx,
                    caller,
                    &authority,
                    job.observation.as_ref().map(|_| turn_id),
                    matches!(
                        activity,
                        Some(TurnJobActivity::Waiting | TurnJobActivity::Cancelling)
                    ),
                )?;
                if job
                    .observation
                    .as_ref()
                    .is_some_and(|observation| observation.result.is_some())
                    && !turn.is_some_and(|metadata| metadata.has_result)
                {
                    return Err(Error::Denied("original Turn result unavailable"));
                }
                if let (None, Some(TurnJobActivity::Settled { outcome })) =
                    (&job.observation, activity)
                {
                    let inherited = crate::history_owner::inherited_outcome_in(
                        tx,
                        caller,
                        &authority.session,
                        &authority.branch,
                        turn_id,
                    )?;
                    if !inherited
                        .is_some_and(|(current, _)| activity::settled_outcome(current) == *outcome)
                    {
                        return Err(Error::Denied("original inherited outcome unavailable"));
                    }
                }
                crate::harness_binding::require_job_harness_view_in(
                    tx,
                    caller,
                    origin_ref,
                    agent_ref,
                    admitted_harness,
                )
            }
            JobSnapshotValue::Source { job } => {
                host_operation::sources::require_source_job_view_in(tx, caller, origin_ref, job)
            }
            JobSnapshotValue::Finite { .. } => Err(Error::Unavailable(
                "finite Job requires its original manager",
            )),
        })
    }

    /// Agent or Turn metadata under the caller's origin, target and source
    /// gates. The Agent revision is not a snapshot version or disclosure grant.
    pub fn agent_job_status(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        reference: &str,
    ) -> Result<(u64, ObservationValue)> {
        let (agent_ref, turn) =
            host_operation::canonical_target(reference, reference.contains("/t:"))?;
        self.read_agent_snapshot(|c| {
            let authority = turn_observation::authorize_read_in(c, caller, origin_ref, &agent_ref)?;
            let (value, _) = agent_or_turn_in(
                c,
                caller,
                origin_ref,
                &agent_ref,
                &authority,
                turn.map(|id| (reference, id)),
                SnapshotContent::Status,
            )?;
            let rev = match &value {
                ObservationValue::Agent { agent, .. } => agent.rev,
                _ => target_revision(c, &authority)?,
            };
            Ok((rev, value))
        })
    }

    /// Compare only the persisted Agent revision, reauthorizing both Views
    /// after each wake. A caller must still obtain a fresh authorized status.
    pub async fn agent_revision_watch(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        agent_ref: &str,
        after: u64,
        wait_ms: u64,
    ) -> Result<u64> {
        self.watch_while(
            wait_ms,
            || {
                self.read_agent_snapshot(|c| {
                    let authority =
                        turn_observation::authorize_read_in(c, caller, origin_ref, agent_ref)?;
                    target_revision(c, &authority)
                })
            },
            |rev| *rev == after,
        )
        .await
    }

    /// Read an exact Agent, Turn or durable source from one authorized snapshot.
    ///
    /// Reusing a cursor never advances retained state. Current origin, target and
    /// original source gates run before comparison. Scope/authority changes make
    /// an earlier cursor stale; a changed public projection returns a snapshot.
    /// Missing Turns remain explicit values, not an unchanged/empty response.
    pub fn observation_read<'a>(
        &self,
        content: SnapshotContent,
        caller: impl Into<ObservationCaller<'a>>,
        origin_ref: &str,
        canonical_ref: &str,
        after: Option<&str>,
    ) -> Result<ObservationOutcome> {
        enum Target {
            Source(aw_control::SourceJobRef),
            AgentOrTurn(String, Option<u64>),
        }
        let target = if canonical_ref.contains("/j:") {
            Target::Source(
                aw_control::SourceJobRef::new(canonical_ref)
                    .map_err(|_| Error::Protocol("invalid durable source job ref"))?,
            )
        } else {
            let (agent, turn) =
                host_operation::canonical_target(canonical_ref, canonical_ref.contains("/t:"))?;
            Target::AgentOrTurn(agent, turn)
        };
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let ObservationCaller {
            principal: caller,
            child,
        } = caller.into();
        if let Some(child) = child {
            let matches = match child {
                ChildObservation::Agent(key) => {
                    host_operation::created_child_in(&transaction, caller, origin_ref, key)?
                        .as_str()
                        == canonical_ref
                }
                ChildObservation::Turn(keys) => {
                    host_operation::child_turn_in(&transaction, caller, origin_ref, keys)?.as_str()
                        == canonical_ref
                }
            };
            if !matches {
                return Err(Error::Denied("outside selected child observation"));
            }
        }
        let (authority, value, disclosure) = match target {
            Target::Source(job_ref) => {
                let (authority, node, job) =
                    crate::source_job_snapshot_in(&transaction, caller, origin_ref, &job_ref)?;
                let source_binding = job.as_ref().and_then(|j| j.source_binding);
                let observation = job.map(|j| aw_control::SourceJobStatus {
                    kind: match j.condition {
                        crate::SourceCondition::Alarm { .. } => aw_control::SourceJobKind::Alarm,
                        crate::SourceCondition::File(_) | crate::SourceCondition::Changes(_) => {
                            aw_control::SourceJobKind::File
                        }
                    },
                    state: j.state,
                    revision: j.version.into(),
                });
                (
                    authority,
                    ObservationValue::Source(aw_control::SourceJobView {
                        job_ref,
                        observation,
                    }),
                    Disclosure {
                        node: Some(node),
                        file_binding: source_binding,
                        ..Default::default()
                    },
                )
            }
            Target::AgentOrTurn(agent_ref, turn) => {
                let authority = turn_observation::authorize_read_in(
                    &transaction,
                    caller,
                    origin_ref,
                    &agent_ref,
                )?;
                let (value, disclosure) = agent_or_turn_in(
                    &transaction,
                    caller,
                    origin_ref,
                    &agent_ref,
                    &authority,
                    turn.map(|id| (canonical_ref, id)),
                    content,
                )?;
                (authority, value, disclosure)
            }
        };
        let scope = StoreScope::load(&transaction)?;
        let source_generation = match &value {
            ObservationValue::Agent { .. } => [0; 32],
            ObservationValue::Turn { .. } | ObservationValue::Source(_) => {
                context::observation_generation(
                    &transaction,
                    caller,
                    &authority.session,
                    disclosure.node.as_deref(),
                )?
            }
        };
        let origin_ceiling =
            crate::history_owner::source::session_ceiling(&transaction, &authority.origin_session)?;
        let target_ceiling = if authority.origin_session == authority.session {
            &origin_ceiling
        } else {
            &crate::history_owner::source::session_ceiling(&transaction, &authority.session)?
        };
        let hidden_harness = matches!(
            &value,
            ObservationValue::Agent {
                selected_harness: aw_control::HarnessSelection::Unavailable,
                ..
            } | ObservationValue::Turn {
                admitted_harness: aw_control::HarnessSelection::Unavailable,
                ..
            }
        );
        let scope_digest = digest(
            b"aw-observation-scope-v1\0",
            &(
                scope.id().as_str(),
                scope.restore_generation(),
                caller.as_str(),
                origin_ref,
                canonical_ref,
                authority.origin.access_generation,
                authority.target.access_generation,
                source_generation,
                &origin_ceiling,
                target_ceiling,
                hidden_harness,
                disclosure.file_binding,
                disclosure.inherited_generation,
                matches!(
                    value,
                    ObservationValue::Agent {
                        activity: Some(_),
                        ..
                    }
                ),
                content == SnapshotContent::Status
                    && matches!(value, ObservationValue::Turn { .. }),
            ),
        )?;
        let snapshot_digest = value_digest(&value)?;
        // Admission/settlement can change the value within this Agent scope. If the visible
        // value is identical, neither a harness nor an active-source regrant revives its version.
        let field_authority = match (&value, disclosure.node.as_deref()) {
            (ObservationValue::Agent { .. }, Some(node)) => {
                let generation = context::observation_generation(
                    &transaction,
                    caller,
                    &authority.session,
                    Some(node),
                )?;
                digest(
                    b"aw-agent-active-turn-authority-v1\0",
                    &(disclosure.harness_generation, generation),
                )?
            }
            _ => digest(
                b"aw-job-harness-authority-v1\0",
                &disclosure.harness_generation,
            )?,
        };
        let outcome = ObservationOutcome::compare(
            &scope_digest,
            &snapshot_digest,
            &field_authority,
            after,
            value,
        )?;
        db(transaction.commit())?;
        Ok(outcome)
    }

    /// Wait at most 30 seconds for a different authorized snapshot.
    ///
    /// The existing process-local Store wake is only a hint. Registration comes
    /// before the first read; every hint and timeout rechecks durable state.
    /// External-process and unsignalled changes can wait until the deadline.
    /// Dropping this future neither consumes a cursor nor changes execution.
    pub async fn observation_watch<'a>(
        &self,
        content: SnapshotContent,
        caller: impl Into<ObservationCaller<'a>>,
        origin_ref: &str,
        canonical_ref: &str,
        after: &str,
        wait_ms: u64,
    ) -> Result<ObservationOutcome> {
        let caller = caller.into();
        self.watch_while(
            wait_ms,
            || self.observation_read(content, caller, origin_ref, canonical_ref, Some(after)),
            |outcome| matches!(outcome, ObservationOutcome::Unchanged { .. }),
        )
        .await
    }

    async fn watch_while<T>(
        &self,
        wait_ms: u64,
        mut read: impl FnMut() -> Result<T>,
        unchanged: impl Fn(&T) -> bool,
    ) -> Result<T> {
        if wait_ms > MAX_OBSERVATION_WAIT_MS {
            return Err(Error::Limit("observation wait_ms must be 0..30000"));
        }
        if wait_ms == 0 {
            return read();
        }
        let mut wake = self.event_wake_receiver();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(wait_ms);
        loop {
            let outcome = read()?;
            if !unchanged(&outcome) || tokio::time::Instant::now() >= deadline {
                return Ok(outcome);
            }
            match tokio::time::timeout_at(deadline, wake.changed()).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) | Err(_) => return read(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_agent_core::{
        AccountOwner, BillingOwner, CredentialCustody, InvocationIdentity, Outcome, TurnJournal,
        TurnRecord as Turn, TurnStart,
    };
    use aw_store_api::{SessionBackend, SessionBinding};
    use rusqlite::params;
    use std::path::PathBuf;

    fn snapshot(outcome: ObservationOutcome) -> (String, ObservationValue) {
        match outcome {
            ObservationOutcome::Snapshot { cursor, value, .. } => (cursor, value),
            other => panic!("expected an authorized snapshot, got {other:?}"),
        }
    }

    async fn change_while_waiting<T>(
        wait: impl std::future::Future<Output = Result<ObservationOutcome>>,
        change: impl FnOnce() -> Result<T>,
    ) -> (Result<ObservationOutcome>, T) {
        let (read, result) = tokio::join!(
            biased;
            tokio::time::timeout(std::time::Duration::from_secs(5), wait),
            async { change().unwrap() }
        );
        (
            read.expect("commit must wake the pending observation"),
            result,
        )
    }

    fn binding() -> SessionBinding {
        SessionBinding {
            working_directory: PathBuf::from("/tmp"),
            tool_root: PathBuf::from("/tmp"),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "fixture".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    #[tokio::test]
    async fn user_and_project_changes_wake_cross_agent_reads_without_revising_the_target() {
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("internal:fixture:observations").unwrap();
        let workspace = store.create_workspace(&owner, None, "Review").unwrap();
        let create = |project: Option<&str>| {
            let (session, branch) = store
                .create_in_workspace(&owner, "Observed", binding(), None, project, None)
                .unwrap();
            crate::agent_owner::canonical_ref(
                &store.connection().unwrap(),
                crate::agent_owner::AgentKey::new(&session.id, &branch.id),
            )
            .unwrap()
        };
        let origin = create(Some(&workspace.id));
        let target = create(None);
        let read = || {
            snapshot(
                store
                    .observation_read(SnapshotContent::Full, &owner, &origin, &target, None)
                    .unwrap(),
            )
        };
        let watch = |after| {
            store.observation_watch(
                SnapshotContent::Full,
                &owner,
                &origin,
                &target,
                after,
                MAX_OBSERVATION_WAIT_MS,
            )
        };
        let revision = store.agent_get(&owner, &target).unwrap().rev;
        let (version, _) = read();
        let (stale, _) = change_while_waiting(watch(&version), || {
            store.link_oidc_identity(&owner, None, "https://issuer.invalid", "observer")
        })
        .await;
        assert_eq!(stale.unwrap(), ObservationOutcome::Stale);

        // Losing the origin's Project hides the target's private harness,
        // even when the caller can still view both Agents.
        let (version, _) = read();
        let (stale, _) = change_while_waiting(watch(&version), || {
            store.archive_workspace(&owner, None, &workspace.id)
        })
        .await;
        assert_eq!(stale.unwrap(), ObservationOutcome::Stale);
        assert!(matches!(
            read().1,
            ObservationValue::Agent {
                selected_harness: aw_control::HarnessSelection::Unavailable,
                ..
            }
        ));
        assert_eq!(store.agent_get(&owner, &target).unwrap().rev, revision);
    }

    #[tokio::test]
    async fn conditional_snapshots_follow_original_state_and_disclosure_authority() {
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("internal:fixture:observations").unwrap();
        let viewer = PrincipalId::new("internal:fixture:observation-viewer").unwrap();
        let source_owner = PrincipalId::new("internal:fixture:observation-source").unwrap();
        let binding = binding();
        let (session, branch) = store.create(&owner, "Observed", binding.clone()).unwrap();
        let bound = store
            .agent_binding(&owner, &session.id, &branch.id)
            .unwrap();
        let agent = format!(
            "/d:{}/i:{}/p:{}/a:{}",
            bound.domain_handle, bound.identity_handle, bound.project_handle, bound.agent_handle
        );
        let read = |actor: &PrincipalId, target: &str, after: Option<&str>| {
            store.observation_read(SnapshotContent::Full, actor, &agent, target, after)
        };
        let (initial, initial_value) = snapshot(read(&owner, &agent, None).unwrap());
        assert!(
            matches!(initial_value, ObservationValue::Agent { agent, activity: Some(state), .. }
            if agent.active_turn.is_none() && state.state == aw_control::AgentJobState::Idle && state.current_turn.get() == 1 && state.queued.get() == 0)
        );
        assert_eq!(initial.len(), OBSERVATION_CURSOR_BYTES);
        assert_eq!(
            read(&owner, &agent, Some(&initial)).unwrap(),
            ObservationOutcome::Unchanged {
                cursor: initial.clone()
            }
        );
        assert!(matches!(
            store
                .observation_watch(SnapshotContent::Full, &owner, &agent, &agent, &initial, 1)
                .await
                .unwrap(),
            ObservationOutcome::Unchanged { .. }
        ));

        // Commit in the registration / first-read gap, without a timer or a
        // scheduler race. Only the original authorized read can return a value.
        let revision = store.agent_get(&owner, &agent).unwrap().rev;
        let mut reads = 0;
        let changed = store
            .watch_while(
                MAX_OBSERVATION_WAIT_MS,
                || {
                    reads += 1;
                    assert_eq!(reads, 1, "the first comparison should already see the edit");
                    assert_eq!(store.inner.event_wake.receiver_count(), 1);
                    store.agent_edit(&owner, &agent, revision, "First read")?;
                    read(&owner, &agent, Some(&initial))
                },
                |outcome| matches!(outcome, ObservationOutcome::Unchanged { .. }),
            )
            .await
            .unwrap();
        let (version, value) = snapshot(changed);
        assert!(
            matches!(value, ObservationValue::Agent { agent, .. } if agent.title == "First read")
        );

        // The Session/branch setter must also wake an already parked public
        // observer. A reread only at the 30s deadline doesn't qualify.
        let revision = store.agent_get(&owner, &agent).unwrap().rev;
        let watch = |target, after| {
            store.observation_watch(
                SnapshotContent::Full,
                &owner,
                &agent,
                target,
                after,
                MAX_OBSERVATION_WAIT_MS,
            )
        };
        let (changed, _) = change_while_waiting(watch(&agent, &version), || {
            store.set_agent_title(&owner, &session.id, &branch.id, revision, "Edited")
        })
        .await;
        let changed = changed.unwrap();
        assert!(matches!(&changed,
            ObservationOutcome::Snapshot { value: ObservationValue::Agent { agent: value, .. }, .. }
                if value.title == "Edited"));
        assert_eq!(read(&owner, &agent, Some(&initial)).unwrap(), changed);

        // Missing, running and completed are real original Turn projections.
        // A final-node attachment changes the snapshot, not its authority scope.
        let turn_ref = format!("{agent}/t:1");
        let (absent, value) = snapshot(read(&owner, &turn_ref, None).unwrap());
        assert!(matches!(
            value,
            ObservationValue::Turn {
                observation: None,
                ..
            }
        ));
        let (_, journal) = store.activate(&owner, &session.id, &branch.id).unwrap();
        let identity = InvocationIdentity {
            actor: owner.clone(),
            account_id: "fixture".into(),
            account_owner: AccountOwner::User(owner.clone()),
            payer: BillingOwner::User(owner.clone()),
            credential_custody: CredentialCustody::UserDevice("fixture".into()),
            credential_version: None,
            inference_executor: "local".into(),
            model: "fixture".into(),
            grant_revision: 1,
        };
        journal
            .begin(
                TurnStart {
                    turn_id: 1,
                    prompt: "observe".into(),
                    identity: identity.clone(),
                }
                .into(),
            )
            .await
            .unwrap();
        let (running, value) = snapshot(read(&owner, &turn_ref, Some(&absent)).unwrap());
        assert!(matches!(value,
            ObservationValue::Turn { observation: Some(value), activity: Some(aw_control::TurnJobActivity::Running), .. }
                if value.status == crate::TurnStatus::Running));
        let registered = store
            .source_job_register(
                &owner,
                &agent,
                "watch-clock",
                &turn_ref,
                &crate::SourceCondition::Alarm {
                    at: 4_102_444_800_000,
                },
                None,
                None,
            )
            .unwrap();
        let (source_version, source_value) =
            snapshot(read(&owner, &registered.job_ref, None).unwrap());
        assert!(matches!(
            source_value,
            ObservationValue::Source(aw_control::SourceJobView {
                observation: Some(aw_control::SourceJobStatus {
                    state: aw_control::SourceJobState::Waiting,
                    ..
                }),
                ..
            })
        ));
        let (changed, cancellation) = tokio::join!(
            store.observation_watch(
                SnapshotContent::Full,
                &owner,
                &agent,
                &registered.job_ref,
                &source_version,
                500
            ),
            async {
                tokio::task::yield_now().await;
                store.source_job_cancel(
                    &owner,
                    &agent,
                    &registered.job_ref,
                    "cancel-clock",
                    Some(1),
                )
            }
        );
        let (request_id, stopped) = cancellation.unwrap();
        assert_eq!(stopped.state, crate::SourceJobState::Cancelled);
        let (stopped_version, stopped_value) = snapshot(changed.unwrap());
        assert_ne!(source_version, stopped_version);
        assert!(matches!(
            stopped_value,
            ObservationValue::Source(aw_control::SourceJobView {
                observation: Some(aw_control::SourceJobStatus {
                    state: aw_control::SourceJobState::Cancelled,
                    ..
                }),
                ..
            })
        ));
        assert_eq!(
            store
                .source_job_cancel(&owner, &agent, &registered.job_ref, "cancel-clock", Some(1))
                .unwrap(),
            (request_id, stopped)
        );
        assert!(matches!(
            read(&owner, &registered.job_ref, Some(&stopped_version)).unwrap(),
            ObservationOutcome::Unchanged { .. }
        ));
        journal
            .finish(
                Turn {
                    id: 1,
                    prompt: "observe".into(),
                    answer: "retained answer".into(),
                    model: identity.model.clone(),
                    profile: identity.account_id.clone(),
                    outcome: Outcome::Completed,
                    meta: None,
                    error: None,
                    actor: Some(owner.clone()),
                    tool_records: Vec::new(),
                    invocations: Vec::new(),
                    context_messages: Vec::new(),
                    needs_reconciliation: false,
                }
                .into(),
            )
            .await
            .unwrap();
        let (_, value) = snapshot(
            store
                .observation_watch(
                    SnapshotContent::Full,
                    &owner,
                    &agent,
                    &turn_ref,
                    &running,
                    0,
                )
                .await
                .unwrap(),
        );
        assert!(matches!(value,
            ObservationValue::Turn { observation: Some(value), .. }
                if value.status == crate::TurnStatus::Completed
                    && value.result.as_ref().unwrap().answer == "retained answer"));
        assert_eq!(
            read(&owner, &registered.job_ref, Some(&stopped_version)).unwrap(),
            ObservationOutcome::Unchanged {
                cursor: stopped_version
            }
        );

        // A status grant must neither select answer bytes nor disclose a digest
        // that could be used to guess the answer. Use two payload projections
        // under the same retained target, permissions and execution state.
        let status = |after: Option<&str>| {
            store.observation_read(SnapshotContent::Status, &owner, &agent, &turn_ref, after)
        };
        let (metadata_version, metadata) = snapshot(status(None).unwrap());
        assert!(
            matches!(metadata, ObservationValue::Turn { observation:Some(job), .. } if job.result.is_none())
        );
        let (answer_version, _) = snapshot(read(&owner, &turn_ref, None).unwrap());
        assert!(matches!(
            status(Some(&answer_version)).unwrap(),
            ObservationOutcome::Stale
        ));
        assert!(matches!(
            read(&owner, &turn_ref, Some(&metadata_version)).unwrap(),
            ObservationOutcome::Stale
        ));
        store.connection().unwrap().execute_batch(
            "CREATE TEMP VIEW nodes AS SELECT seq,id,session_id,parent_id,kind,actor,created_at,
             json_set(payload,'$.answer','different private answer') AS payload FROM main.nodes"
        ).unwrap();
        assert!(matches!(
            status(Some(&metadata_version)).unwrap(),
            ObservationOutcome::Unchanged { .. }
        ));
        assert!(matches!(
            read(&owner, &turn_ref, Some(&answer_version)).unwrap(),
            ObservationOutcome::Snapshot { .. }
        ));
        store
            .connection()
            .unwrap()
            .execute_batch(
                "DROP VIEW temp.nodes;
             CREATE TEMP VIEW nodes AS SELECT seq,id,session_id,parent_id,kind,actor,created_at,
             json('invalid JSON') AS payload FROM main.nodes",
            )
            .unwrap();
        assert!(matches!(
            status(Some(&metadata_version)).unwrap(),
            ObservationOutcome::Unchanged { .. }
        ));
        assert!(read(&owner, &turn_ref, None).is_err());
        store
            .connection()
            .unwrap()
            .execute_batch("DROP VIEW temp.nodes")
            .unwrap();

        // Revocation is an authorization error even with a malformed cursor.
        // Regrant cannot revive the old authority scope.
        let viewer_ref = {
            let connection = store.connection().unwrap();
            let user = crate::ensure_user_for_principal(&connection, &viewer).unwrap();
            format!("/d:{}/i:{user}", bound.domain_handle)
        };
        let permissions = crate::AgentPermissions {
            view: true,
            ..Default::default()
        };
        let revision = store.agent_get(&owner, &agent).unwrap().rev;
        let granted = store
            .agent_access_set_ref(&owner, &agent, &viewer_ref, Some(permissions), revision)
            .unwrap();
        let (viewer_cursor, shared_view) = snapshot(read(&viewer, &agent, None).unwrap());
        assert!(matches!(
            shared_view,
            ObservationValue::Agent { activity: None, .. }
        ));
        let (access, revoked) = change_while_waiting(
            store.observation_watch(
                SnapshotContent::Full,
                &viewer,
                &agent,
                &agent,
                &viewer_cursor,
                MAX_OBSERVATION_WAIT_MS,
            ),
            || {
                store.agent_access_set(
                    &owner,
                    &session.id,
                    &branch.id,
                    &viewer_ref,
                    None,
                    granted.rev,
                )
            },
        )
        .await;
        assert!(matches!(access, Err(Error::Denied(_))));
        assert!(matches!(
            read(&viewer, &agent, Some("invalid")),
            Err(Error::Denied(_))
        ));
        store
            .agent_access_set_ref(&owner, &agent, &viewer_ref, Some(permissions), revoked)
            .unwrap();
        assert_eq!(
            read(&viewer, &agent, Some(&viewer_cursor)).unwrap(),
            ObservationOutcome::Stale
        );

        // Retained immutable provenance points to an original source Session.
        // These rows are a fixture for the original disclosure gate, not a
        // synthetic observation owner or projection.
        let (source, _) = store.create(&source_owner, "Source", binding).unwrap();
        store
            .context_grant_read(
                &source_owner,
                &source.id,
                &owner,
                true,
                vec![identity.account_id.clone()],
            )
            .unwrap();
        let source_user = {
            let connection = store.connection().unwrap();
            let node: String = connection
                .query_row(
                    "SELECT final_node FROM runs WHERE session_id=?1 AND turn_id=1",
                    [&session.id],
                    |row| row.get(0),
                )
                .unwrap();
            connection.execute(
                "INSERT INTO node_dependencies(node_id,source_session,source_node) VALUES(?1,?2,?3)",
                params![node, source.id, source.root_node]
            ).unwrap();
            let user = crate::user_for_principal(&connection, &source_owner)
                .unwrap()
                .unwrap();
            connection.execute(
                "INSERT INTO context_derivations(node_id,source_session,requester,grant_id,requester_user_id)
                 VALUES(?1,?2,?3,'owner',?4)",
                params![node, source.id, source_owner.as_str(), user]
            ).unwrap();
            user
        };
        // The next native Turn inherits the source of its predecessor. A parked Agent
        // comparison discovers its exact admission even before any provider activity.
        let (idle, _) = snapshot(read(&owner, &agent, None).unwrap());
        let (active, begun) = tokio::join!(
            biased;
            tokio::time::timeout(std::time::Duration::from_secs(5), watch(&agent, &idle)),
            journal.begin(TurnStart { turn_id: 2, prompt: "observe active source".into(), identity }.into()),
        );
        begun.unwrap();
        let (active_version, value) = snapshot(active.unwrap().unwrap());
        assert_eq!(
            store.agent_job_status(&owner, &agent, &agent).unwrap().1,
            value
        );
        assert!(
            matches!(value, ObservationValue::Agent { agent, .. } if agent.active_turn == Some(2))
        );
        let inspect = || store.agent_get_with_summaries(&owner, &agent).unwrap();
        let listed = |project| {
            store
                .host_agent_list(&owner, &agent, project, None, 16)
                .unwrap()
                .into_iter()
                .find(|row| row.canonical_ref == agent)
                .unwrap()
        };
        let running = inspect();
        assert_eq!(running.agent.active_turn, Some(2));
        assert_eq!(listed(&running.agent.project_ref), running.agent);
        assert_eq!(store.agent_get(&owner, &agent).unwrap(), running.agent);
        assert_eq!(running.work.unwrap().current_turn.get(), 2);
        let (source_cursor, _) = snapshot(read(&owner, &turn_ref, None).unwrap());
        // Park observations of the completed answer and the active Turn's Agent before revocation.
        let (agent_change, (turn_change, _)) = tokio::join!(
            biased;
            tokio::time::timeout(std::time::Duration::from_secs(5), watch(&agent, &active_version)),
            change_while_waiting(watch(&turn_ref, &source_cursor), || {
                store.grant(&source_owner, &source.id, &owner, None)
            }),
        );
        assert!(matches!(turn_change, Err(Error::Denied(_))));
        assert_eq!(agent_change.unwrap().unwrap(), ObservationOutcome::Stale);
        assert!(matches!(snapshot(read(&owner, &agent, None).unwrap()).1,
            ObservationValue::Agent { agent, activity: None, .. } if agent.active_turn.is_none()));
        let hidden = inspect();
        assert_eq!(hidden.agent.active_turn, None);
        assert_eq!(listed(&hidden.agent.project_ref), hidden.agent);
        assert_eq!(
            store
                .branch_agent_snapshot(&owner, &session.id, &branch.id)
                .unwrap(),
            hidden.agent
        );
        assert_eq!(
            store.host_agent_get(&owner, &agent, &agent).unwrap(),
            hidden.agent
        );
        assert_eq!(hidden.work, None);
        assert_eq!(hidden.inputs, running.inputs);
        // A hidden Turn still excludes standalone publication.
        let types = aw_agent_core::EventTypeRegistry::new();
        let key = types
            .register::<serde_json::Value>("fixture", "busy", 1)
            .unwrap();
        assert!(matches!(
            store.prepare_event_publication(
                &owner,
                agent.as_str(),
                aw_control::OperationKey::new("busy").unwrap(),
                &types,
                &key,
                serde_json::Value::Null,
            ),
            Err(Error::Denied(
                "host Event needs control of an idle open Agent"
            ))
        ));
        store
            .grant(&source_owner, &source.id, &owner, Some(false))
            .unwrap();
        assert_eq!(
            read(&owner, &turn_ref, Some(&source_cursor)).unwrap(),
            ObservationOutcome::Stale
        );

        assert_eq!(
            read(&owner, &agent, Some(&active_version)).unwrap(),
            ObservationOutcome::Stale
        );

        // The derivation requester is a different stable user. Their device
        // change also invalidates the observer's retained Turn version.
        let (before, _) = snapshot(read(&owner, &turn_ref, None).unwrap());
        let (stale, _) = change_while_waiting(watch(&turn_ref, &before), || {
            store.register_identity_device_key(&source_owner, &"ab".repeat(32))
        })
        .await;
        assert_eq!(stale.unwrap(), ObservationOutcome::Stale);

        // Suspension denies the read; reactivation cannot revive its version.
        let (requester_cursor, _) = snapshot(read(&owner, &turn_ref, None).unwrap());
        store.connection().unwrap().execute(
            "UPDATE users SET status='suspended',security_epoch=security_epoch+1 WHERE user_id=?1",
            [&source_user]
        ).unwrap();
        assert!(matches!(
            read(&owner, &turn_ref, Some(&requester_cursor)),
            Err(Error::Denied(_))
        ));
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE users SET status='active',security_epoch=security_epoch+1 WHERE user_id=?1",
                [&source_user],
            )
            .unwrap();
        assert_eq!(
            read(&owner, &turn_ref, Some(&requester_cursor)).unwrap(),
            ObservationOutcome::Stale
        );

        #[cfg(feature = "multiplayer")]
        {
            // A draft-only source reader has the same revoke/regrant fence.
            store
                .grant(&source_owner, &source.id, &owner, None)
                .unwrap();
            store
                .set_draft_mode(&source_owner, &source.id, crate::DraftMode::On)
                .unwrap();
            let grant = crate::DraftGrant {
                can_read: true,
                can_edit: false,
                can_submit: false,
                can_manage: false,
                presence_read: false,
            };
            store
                .set_draft_grant(&source_owner, &source.id, &owner, Some(grant.clone()))
                .unwrap();
            let (draft_cursor, _) = snapshot(read(&owner, &turn_ref, None).unwrap());
            store
                .set_draft_grant(&source_owner, &source.id, &owner, None)
                .unwrap();
            assert!(matches!(
                read(&owner, &turn_ref, Some(&draft_cursor)),
                Err(Error::Denied(_))
            ));
            store
                .set_draft_grant(&source_owner, &source.id, &owner, Some(grant))
                .unwrap();
            assert_eq!(
                read(&owner, &turn_ref, Some(&draft_cursor)).unwrap(),
                ObservationOutcome::Stale
            );
        }

        let (before_restore, _) = snapshot(read(&owner, &turn_ref, None).unwrap());
        {
            let connection = store.connection().unwrap();
            let next = StoreScope::load(&connection).unwrap().restore_generation() + 1;
            connection
                .execute(
                    "UPDATE store_meta SET value=?1 WHERE key='restore_generation'",
                    [next.to_string()],
                )
                .unwrap();
        }
        assert_eq!(
            read(&owner, &turn_ref, Some(&before_restore)).unwrap(),
            ObservationOutcome::Stale
        );
    }
}
