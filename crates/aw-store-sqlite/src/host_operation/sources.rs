//! Clock and filesystem source Jobs are owned by their issuing Turn.
//! Registration, operation lookup and optional one-shot delivery share a transaction.
mod changes;
pub(crate) use changes::{authorize_stream_in, file_change_subscription_in};
mod condition;
use super::*;
use crate::{
    event_source::{self, emit_from, SystemEvent, SystemOrigin},
    turn_observation, SourceCondition, SourceJobRegistration,
};
use aw_control::sources::ChangeStream;
use rusqlite::{OptionalExtension, TransactionBehavior};

pub use aw_control::SourceJobState;

const MAX_WAITING: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceJob {
    pub job_ref: String,
    pub parent_turn_ref: String,
    pub condition: SourceCondition,
    pub version: u64,
    pub state: SourceJobState,
    pub created_by: String,
    /// Host-only evidence for the original file root and read grant.
    pub source_binding: Option<[u8; 32]>,
    pub stream: Option<ChangeStream>,
}

impl SourceJob {
    fn require_original_alarm(&self, caller: &PrincipalId, origin: &str) -> Result<()> {
        if self.created_by != caller.as_str()
            || !matches!(self.condition, SourceCondition::Alarm { .. })
            || canonical_target(&self.parent_turn_ref, true)?.0 != origin
        {
            return Err(Error::Denied("original alarm unavailable"));
        }
        Ok(())
    }

    /// Project the original cancellation fact without exposing native registration evidence.
    pub fn into_cancel_receipt(self, request_id: String) -> Result<aw_control::CancelReceipt> {
        let target = aw_control::SourceJobRef::new(self.job_ref)
            .map_err(|_| Error::Storage("invalid stored source job target"))?
            .into();
        let state = match self.state {
            SourceJobState::Cancelled => aw_control::ControlState::Applied,
            SourceJobState::Completed | SourceJobState::Failed => {
                aw_control::ControlState::Rejected
            }
            SourceJobState::Waiting => {
                return Err(Error::Storage("unsettled source cancellation receipt"))
            }
        };
        Ok(aw_control::CancelReceipt {
            target,
            request_id,
            state,
        })
    }

    fn registration(&self) -> SourceJobRegistration {
        SourceJobRegistration {
            job_ref: self.job_ref.clone(),
            parent_turn_ref: self.parent_turn_ref.clone(),
            condition: self.condition.clone(),
            stream: self.stream.clone(),
        }
    }
}

pub(crate) fn source_wake_matches_in(
    c: &Connection,
    job: &str,
    recipient: &str,
    concrete: &str,
    selector: &str,
    generation: u64,
) -> Result<bool> {
    if concrete != selector || !concrete.ends_with(".e:settled") || !job.contains("/j:src_") {
        return Ok(false);
    }
    db(c.query_row("SELECT EXISTS(SELECT 1 FROM durable_source_jobs WHERE job_ref=?1 AND origin_ref=?2 AND wake_generation=?3 AND state!='waiting')",
        params![job,recipient,generation],|r|r.get(0)))
}

fn row_in(c: &Connection, job_ref: &str) -> Result<Option<SourceJob>> {
    type StoredJob = (
        String,
        String,
        String,
        String,
        u64,
        Option<[u8; 32]>,
        Option<String>,
    );
    let row: Option<StoredJob> = db(c
        .query_row(
            "SELECT parent_turn_ref, condition_json, created_by, state, version, source_binding, start_checkpoint
         FROM durable_source_jobs WHERE job_ref=?1",
            [job_ref],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .optional())?;
    row.map(
        |(parent_turn_ref, encoded, created_by, state, version, source_binding, checkpoint)| {
            let state = match state.as_str() {
                "waiting" => SourceJobState::Waiting,
                "completed" => SourceJobState::Completed,
                "cancelled" => SourceJobState::Cancelled,
                "failed" => SourceJobState::Failed,
                _ => return Err(Error::Storage("invalid source Job state")),
            };
            Ok(SourceJob {
                job_ref: job_ref.to_owned(),
                parent_turn_ref,
                condition: condition::decode(&encoded)?,
                created_by,
                state,
                version,
                source_binding,
                stream: checkpoint
                    .map(|token| changes::stream(job_ref, token))
                    .transpose()?,
            })
        },
    )
    .transpose()
}

fn source_parent_in(
    c: &Connection,
    caller: &PrincipalId,
    origin: &str,
    agent: &str,
    turn: u64,
) -> Result<(
    turn_observation::ReadAuthority,
    turn_observation::TurnMetadata,
)> {
    let authority = turn_observation::authorize_read_in(c, caller, origin, agent)?;
    let parent = turn_observation::metadata_in(c, caller, &authority, turn)?
        .ok_or(Error::Denied("source parent Turn is unavailable"))?;
    Ok((authority, parent))
}

struct SourceWriter {
    session: String,
    branch: String,
    turn: u64,
    access_generation: [u8; 32],
    writer_epoch: u64,
}

impl SourceWriter {
    fn require_project(&self, c: &Connection) -> Result<()> {
        crate::resources::project::require_active_agent_project(
            c,
            agent_owner::AgentKey::new(&self.session, &self.branch),
        )
    }
}

fn source_writer_in(
    c: &Connection,
    caller: &PrincipalId,
    origin: &str,
    parent: &str,
) -> Result<SourceWriter> {
    let (agent, turn) = turn_observation::exact_turn_target(parent)?;
    if agent != origin {
        return Err(Error::Denied("source requires the issuing Agent origin"));
    }
    let (authority, _) = source_parent_in(c, caller, origin, &agent, turn)?;
    let owner = agent_owner::AgentKey::new(&authority.session, &authority.branch);
    let access = agent_owner::authorize_permission(c, caller, owner, AgentPermission::Control)?;
    let writer = crate::workspace_writer::require_workspace_writer_for_session(c, owner.session)?;
    if agent_owner::lifecycle(c, owner)?.0 != "open" {
        return Err(Error::Conflict("source requires an open Agent"));
    }
    Ok(SourceWriter {
        session: authority.session,
        branch: authority.branch,
        turn,
        access_generation: access.access_generation,
        writer_epoch: writer.writer_epoch,
    })
}

/// Current authority for origin-scoped source access. Compare both values to the registration.
fn source_control_authority(
    c: &Connection,
    caller: &PrincipalId,
    origin: &str,
) -> Result<([u8; 32], u64)> {
    let (session, branch, _) = authorized_origin_in(c, caller, origin)?;
    let access = agent_owner::authorize_permission(
        c,
        caller,
        agent_owner::AgentKey::new(&session, &branch),
        AgentPermission::Control,
    )?;
    let writer = crate::workspace_writer::require_workspace_writer_for_session(c, &session)?;
    Ok((access.access_generation, writer.writer_epoch))
}

enum CancelScope<'a> {
    Any,
    Model(&'a aw_agent_core::AgentExecutionBinding, u64),
    Alarm,
    DirectoryWatch(&'a [u8; 32]),
}

/// Reissuing a grant cannot revive an observation under the old grant.
fn authorize_driver_in(
    c: &Connection,
    creator: &PrincipalId,
    origin: &str,
    parent: &str,
    original: ([u8; 32], u64),
    file_bound: bool,
) -> Result<()> {
    let current = source_writer_in(c, creator, origin, parent)?;
    if original != (current.access_generation, current.writer_epoch) {
        return Err(Error::Denied("original source authority changed"));
    }
    if file_bound {
        current.require_project(c)?;
    }
    Ok(())
}

fn authorize_settlement(
    c: &Connection,
    creator: &PrincipalId,
    origin: &str,
    row: &SourceJob,
) -> Result<()> {
    let mut query = db(c.prepare_cached(
        "SELECT access_generation,writer_epoch FROM durable_source_jobs WHERE job_ref=?1",
    ))?;
    let original = db(query.query_row([&row.job_ref], |r| Ok((r.get(0)?, r.get(1)?))))?;
    authorize_driver_in(
        c,
        creator,
        origin,
        &row.parent_turn_ref,
        original,
        row.source_binding.is_some(),
    )
}

fn source_job_read_in(
    c: &Connection,
    caller: &PrincipalId,
    origin: &str,
    job_ref: &str,
) -> Result<Option<SourceJob>> {
    let reference = aw_control::SourceJobRef::new(job_ref)
        .map_err(|_| Error::Protocol("expected an exact source Job ref"))?;
    source_job_snapshot_in(c, caller, origin, &reference).map(|(_, _, row)| row)
}

fn source_job_parent_in(
    c: &Connection,
    caller: &PrincipalId,
    origin: &str,
    reference: &aw_control::SourceJobRef,
) -> Result<(
    turn_observation::ReadAuthority,
    turn_observation::TurnMetadata,
)> {
    let (agent, turn) = turn_observation::exact_turn_target(reference.parent_turn_ref())?;
    source_parent_in(c, caller, origin, &agent, turn)
}

fn require_source_job_caller(
    caller: &PrincipalId,
    created_by: &str,
    file_bound: bool,
) -> Result<()> {
    if file_bound && created_by != caller.as_str() {
        return Err(Error::Denied(
            "file source Job requires its original caller",
        ));
    }
    Ok(())
}

/// Read the SourceJob and the exact parent's disclosure in one pass.
pub(crate) fn source_job_snapshot_in(
    c: &Connection,
    caller: &PrincipalId,
    origin: &str,
    reference: &aw_control::SourceJobRef,
) -> Result<(turn_observation::ReadAuthority, String, Option<SourceJob>)> {
    let (authority, parent) = source_job_parent_in(c, caller, origin, reference)?;
    let row = row_in(c, reference.as_str())?;
    if let Some(row) = &row {
        require_source_job_caller(caller, &row.created_by, row.source_binding.is_some())?;
    }
    Ok((authority, parent.disclosure_node, row))
}

/// Recheck a captured public View without reading the private condition or
/// stream checkpoint, or projecting a new status after the callback.
pub(crate) fn require_source_job_view_in(
    c: &Connection,
    caller: &PrincipalId,
    origin: &str,
    view: &aw_control::SourceJobView,
) -> Result<()> {
    source_job_parent_in(c, caller, origin, &view.job_ref)?;
    let mut query = db(c.prepare_cached(
        "SELECT created_by,source_binding FROM durable_source_jobs WHERE job_ref=?1",
    ))?;
    let fact: Option<(String, Option<[u8; 32]>)> = db(query
        .query_row([view.job_ref.as_str()], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .optional())?;
    match fact {
        Some((created_by, binding)) => {
            require_source_job_caller(caller, &created_by, binding.is_some())
        }
        None if view.observation.is_some() => Err(Error::Denied("original source Job unavailable")),
        None => Ok(()),
    }
}

fn make_locator(
    c: &Connection,
    caller: &PrincipalId,
    origin: &str,
    key: &str,
    kind: HostOperationKind,
    fingerprint: String,
) -> Result<Locator> {
    let (session, branch, user) = authorized_origin_in(c, caller, origin)?;
    Ok(Locator {
        version: 1,
        request_id: operation_request_id(&user, &session, &branch, key)?,
        caller_user: user,
        origin_branch: branch.clone(),
        fingerprint,
        kind,
        target_session: session,
        target_branch: branch,
        creation: None,
    })
}

fn registration_fingerprint(
    parent: &str,
    encoded: &str,
    wake: bool,
    binding: Option<&[u8; 32]>,
) -> String {
    hash_parts(
        b"aw-source-register-v1",
        &[
            parent.as_bytes(),
            encoded.as_bytes(),
            &[u8::from(wake)],
            binding.map_or(&[], |v| v.as_slice()),
        ],
    )
}

pub(super) fn receipt_in(
    c: &Connection,
    caller: &PrincipalId,
    origin: &str,
    locator: &Locator,
) -> Result<HostOperationReceipt> {
    let query = if locator.kind == HostOperationKind::SourceRegister {
        "SELECT job_ref FROM durable_source_jobs WHERE create_request=?1"
    } else {
        "SELECT job_ref FROM durable_source_cancellations WHERE request_id=?1"
    };
    let reference: String = db(c.query_row(query, [&locator.request_id], |r| r.get(0)))?;
    let row = source_job_read_in(c, caller, origin, &reference)?
        .ok_or(Error::Storage("original source Job is missing"))?;
    if locator.kind == HostOperationKind::SourceRegister {
        Ok(HostOperationReceipt::SourceRegister(row.registration()))
    } else {
        Ok(HostOperationReceipt::SourceCancel {
            request_id: locator.request_id.clone(),
            job: row,
        })
    }
}

fn existing(
    c: &Connection,
    caller: &PrincipalId,
    origin: &str,
    locator: &Locator,
) -> Result<Option<HostOperationReceipt>> {
    let Some(prior) =
        nonfinite_locator_in(c, caller, &locator.target_session, &locator.request_id)?
    else {
        return Ok(None);
    };
    if prior != *locator {
        return Err(Error::Conflict(
            "host operation key was reused with changed semantics",
        ));
    }
    receipt_in(c, caller, origin, locator).map(Some)
}

fn settle(
    c: &Connection,
    job: &mut SourceJob,
    actor: &PrincipalId,
    terminal: SourceJobState,
) -> Result<()> {
    if job.state != SourceJobState::Waiting {
        return Ok(());
    }
    let (_, turn) = canonical_target(&job.parent_turn_ref, true)?;
    settle_waiting(c, &job.job_ref, turn, job.stream.is_some(), actor, terminal)?;
    job.version = 2;
    job.state = terminal;
    Ok(())
}

/// Close retires the logical wait, not the file grant or a driver observation.
/// Do not read the condition, mint a user cancellation receipt or change a terminal fact.
pub(crate) fn cancel_waiting_in(
    c: &Connection,
    agent: agent_owner::AgentKey<'_>,
    origin: &str,
    actor: &PrincipalId,
) -> Result<()> {
    let waiting = {
        let mut query = db(c.prepare(
            "SELECT job_ref,turn_id,start_checkpoint IS NOT NULL,
                    owner_session=?2 AND owner_branch=?3 AND parent_turn_ref=?1||'/t:'||turn_id
             FROM durable_source_jobs WHERE origin_ref=?1 AND state='waiting' LIMIT ?4",
        ))?;
        let rows = db(query.query_map(
            params![origin, agent.session, agent.branch, MAX_WAITING + 1],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, u64>(1)?,
                    r.get::<_, bool>(2)?,
                    r.get::<_, bool>(3)?,
                ))
            },
        ))?;
        db(rows.collect::<rusqlite::Result<Vec<_>>>())?
    };
    if waiting.len() > MAX_WAITING {
        return Err(Error::Storage("source Job capacity exceeded"));
    }
    for (reference, turn, stream, owned) in waiting {
        let job = aw_control::SourceJobRef::new(reference)
            .map_err(|_| Error::Storage("invalid stored source Job"))?;
        if !owned || job.parent_turn_ref() != format!("{origin}/t:{turn}") {
            return Err(Error::Storage("source Job differs from closing Agent"));
        }
        settle_waiting(
            c,
            job.as_str(),
            Some(turn),
            stream,
            actor,
            SourceJobState::Cancelled,
        )?;
    }
    Ok(())
}

fn settle_waiting(
    c: &Connection,
    reference: &str,
    turn: Option<u64>,
    stream: bool,
    actor: &PrincipalId,
    terminal: SourceJobState,
) -> Result<()> {
    let state = match terminal {
        SourceJobState::Completed => "completed",
        SourceJobState::Cancelled => "cancelled",
        SourceJobState::Failed => "failed",
        _ => return Err(Error::Storage("invalid source transition")),
    };
    let changed = db(c.execute(
        "UPDATE durable_source_jobs SET state=?1,version=2 WHERE job_ref=?2 AND state='waiting'",
        params![state, reference],
    ))?;
    if changed != 1 {
        return Err(Error::Conflict("source Job changed before settlement"));
    }
    if !stream && event_source::next_event_revision(c, reference)? != 1 {
        return Err(Error::Storage("clock Job Event revision is not initial"));
    }
    emit_from(
        c,
        reference,
        SystemOrigin::Source(actor, turn),
        &[SystemEvent::new("result"), SystemEvent::new("settled")],
    )?;
    Ok(())
}

impl SessionStore {
    /// An already-committed constructor explicitly requested automatic delivery.
    /// Recover its exact, terminal one-shot when the bound driver attaches again.
    pub fn source_wake_pending(
        &self,
        caller: &PrincipalId,
        recipient: &str,
        subject: &str,
        generation: u64,
    ) -> Result<bool> {
        if !subject.contains(".j:src_") || !subject.ends_with(".e:settled") {
            return Ok(false);
        }
        let event = aw_control::events::EventSubject::parse(subject)
            .map_err(|_| Error::Storage("invalid stored source subscription"))?;
        let c = self.connection()?;
        let (s, b, _) = authorized_origin_in(&c, caller, recipient)?;
        crate::event_subscription::authorize_management(
            &c,
            caller,
            agent_owner::AgentKey::new(&s, &b),
        )?;
        if agent_owner::lifecycle(&c, agent_owner::AgentKey::new(&s, &b))?.0 != "open" {
            return Ok(false);
        }
        source_wake_matches_in(
            &c,
            event.source_ref(),
            recipient,
            subject,
            subject,
            generation,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn source_job_register(
        &self,
        caller: &PrincipalId,
        origin: &str,
        key: &str,
        parent: &str,
        condition: &SourceCondition,
        wake_authority: Option<&str>,
        source_binding: Option<&[u8; 32]>,
    ) -> Result<SourceJobRegistration> {
        self.source_job_register_with_status(
            caller,
            origin,
            key,
            parent,
            condition,
            wake_authority,
            source_binding,
        )
        .map(|(registration, _)| registration)
    }

    /// Reports whether this transaction created the source. Only the creator's
    /// prearmed native monitor covers the event sequence from registration.
    #[allow(clippy::too_many_arguments)]
    pub fn source_job_register_with_status(
        &self,
        caller: &PrincipalId,
        origin: &str,
        key: &str,
        parent: &str,
        condition: &SourceCondition,
        wake_authority: Option<&str>,
        source_binding: Option<&[u8; 32]>,
    ) -> Result<(SourceJobRegistration, bool)> {
        self.host_source_job_register(
            caller,
            origin.into(),
            key,
            parent,
            condition,
            wake_authority.map(|wake| EventWake::Existing(wake.into())),
            source_binding,
        )
    }

    /// Pin the registered root and select the Control generation before native
    /// watch I/O. Only the capability probe has no issuing Turn yet.
    pub fn hold_file_source_layout(
        &self,
        caller: &PrincipalId,
        binding: &aw_agent_core::AgentExecutionBinding,
        writer_epoch: u64,
        parent: Option<&str>,
        tool_root: &std::path::Path,
    ) -> Result<(crate::SandboxLayoutUse, [u8; 32])> {
        self.hold_bound_layout(binding, tool_root, |tx, _| {
            let origin = binding.canonical_ref();
            let (access, writer) = match parent {
                Some(parent) => {
                    let owner = source_writer_in(tx, caller, origin, parent)?;
                    (owner.access_generation, owner.writer_epoch)
                }
                None => source_control_authority(tx, caller, origin)?,
            };
            crate::workspace_writer::require_epoch(writer, writer_epoch)?;
            Ok(access)
        })
    }

    /// Persist a selected wake only with a fresh registration by the original driver.
    #[allow(clippy::too_many_arguments)]
    pub fn host_source_job_register(
        &self,
        caller: &PrincipalId,
        driver: crate::AgentStateOrigin<'_>,
        key: &str,
        parent: &str,
        condition: &SourceCondition,
        wake_authority: Option<EventWake>,
        source_binding: Option<&[u8; 32]>,
    ) -> Result<(SourceJobRegistration, bool)> {
        let origin = driver.reference;
        let due = match condition {
            SourceCondition::Alarm { at } if source_binding.is_none() => Some(
                i64::try_from(*at)
                    .map_err(|_| Error::Limit("alarm deadline exceeds supported range"))?,
            ),
            SourceCondition::File(watch) if source_binding.is_some() => {
                watch
                    .validate()
                    .map_err(|_| Error::Protocol("invalid file watch"))?;
                None
            }
            SourceCondition::Changes(watch) if source_binding.is_some() => {
                watch
                    .validate()
                    .map_err(|_| Error::Protocol("invalid continuous file watch"))?;
                None
            }
            _ => return Err(Error::Denied("source binding differs from its condition")),
        };
        let encoded = condition::encode(condition)?;
        let fp =
            registration_fingerprint(parent, &encoded, wake_authority.is_some(), source_binding);
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let locator = make_locator(
            &tx,
            caller,
            origin,
            key,
            HostOperationKind::SourceRegister,
            fp,
        )?;
        if let Some(receipt) = existing(&tx, caller, origin, &locator)? {
            let HostOperationReceipt::SourceRegister(r) = receipt else {
                return Err(Error::Storage("invalid source registration receipt"));
            };
            return Ok((r, false));
        }
        let writer = source_writer_in(&tx, caller, origin, parent)?;
        if source_binding.is_some() {
            writer.require_project(&tx)?;
        }
        let SourceWriter {
            session,
            branch,
            turn,
            access_generation: registration_access,
            writer_epoch,
        } = writer;
        if let Some(expected) = driver.writer_epoch {
            crate::workspace_writer::require_epoch(writer_epoch, expected)?;
        }
        let count: usize = db(tx.query_row(
            "SELECT count(*) FROM durable_source_jobs WHERE origin_ref=?1 AND state='waiting'",
            [origin],
            |r| r.get(0),
        ))?;
        if count >= MAX_WAITING {
            return Err(Error::Limit("pending source Job capacity exhausted"));
        }
        let job_ref = format!("{parent}/j:{}", crate::id("src")?);
        let registration = SourceJobRegistration {
            job_ref: job_ref.clone(),
            parent_turn_ref: parent.to_owned(),
            condition: condition.clone(),
            stream: if matches!(condition, SourceCondition::Changes(_)) {
                Some(changes::start_stream(&tx, caller, origin, &job_ref)?)
            } else {
                None
            },
        };
        let generation = if let Some(authority) = wake_authority {
            let reference = match authority {
                EventWake::Existing(reference) => reference,
                EventWake::Selected(selection) => {
                    let EventWakeSelection {
                        admission,
                        writer_epoch: epoch,
                    } = *selection;
                    crate::workspace_writer::require_epoch(writer_epoch, epoch)?;
                    Self::store_wake_admission_in(&tx, &admission)?;
                    admission.authority_ref
                }
            };
            Some(
                Self::subscribe_source_wake_in(&tx, caller, &job_ref, origin, &reference)?
                    .generation
                    .ok_or(Error::Storage("missing one-shot subscription generation"))?,
            )
        } else {
            None
        };
        db(tx.execute(
            "INSERT INTO durable_source_jobs(
                 job_ref,parent_turn_ref,origin_ref,owner_session,owner_branch,turn_id,
                 created_by,create_request,condition_json,next_check_ms,source_binding,wake_generation,
                 access_generation,writer_epoch,start_checkpoint,state,version
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,'waiting',1)",
            params![
                job_ref,
                parent,
                origin,
                session,
                branch,
                turn,
                caller.as_str(),
                locator.request_id,
                encoded,
                due,
                source_binding.map(|v| v.as_slice()),
                generation,
                registration_access.as_slice(),
                writer_epoch,
                registration.stream.as_ref().map(|s| s.after.as_str()),
            ],
        ))?;
        record_locator_in(&tx, &session, caller, &locator)?;
        db(tx.commit())?;
        self.signal_event_wake();
        Ok((registration, true))
    }

    pub fn source_job_get(
        &self,
        caller: &PrincipalId,
        origin: &str,
        reference: &str,
    ) -> Result<Option<SourceJob>> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        source_job_read_in(&tx, caller, origin, reference)
    }

    /// For attached alarm discovery, check the origin's current source authority.
    /// For a selected Job, require its original caller, origin, grant and writer in one snapshot.
    pub fn authorize_alarm_observation(
        &self,
        caller: &PrincipalId,
        origin: &str,
        source: Option<&aw_control::SourceJobRef>,
    ) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let Some(job) = source else {
            return source_control_authority(&tx, caller, origin).map(drop);
        };
        let registration =
            row_in(&tx, job.as_str())?.ok_or(Error::Denied("original alarm unavailable"))?;
        registration.require_original_alarm(caller, origin)?;
        authorize_settlement(&tx, caller, origin, &registration)
    }

    pub fn source_job_cancel<'a>(
        &self,
        caller: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        reference: &str,
        key: &str,
        expected: Option<u64>,
    ) -> Result<(String, SourceJob)> {
        self.cancel_source(
            caller,
            origin.into(),
            reference,
            key,
            expected,
            CancelScope::Any,
        )
    }

    /// The invoking Turn can differ from the Job's parent. Only a fresh cancellation
    /// needs that Turn to remain active; the original ToolCall key recovers its fact.
    pub fn model_source_job_cancel(
        &self,
        caller: &PrincipalId,
        owner: &aw_agent_core::AgentExecutionBinding,
        turn: u64,
        reference: &aw_control::SourceJobRef,
        key: &aw_control::OperationKey,
        expected: Option<u64>,
    ) -> Result<aw_control::CancelReceipt> {
        let (id, job) = self.cancel_source(
            caller,
            owner.canonical_ref().into(),
            reference.as_str(),
            key.as_str(),
            expected,
            CancelScope::Model(owner, turn),
        )?;
        job.into_cancel_receipt(id)
    }

    /// The caller holds the native file grant. Match its exact registration, access generation
    /// and writer epoch in the same transaction that records the cancellation.
    pub fn cancel_directory_watch<'a>(
        &self,
        caller: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        job: &aw_control::SourceJobRef,
        key: &str,
        expected: Option<u64>,
        binding: &[u8; 32],
    ) -> Result<aw_control::CancelReceipt> {
        let (id, job) = self.cancel_source(
            caller,
            origin.into(),
            job.as_str(),
            key,
            expected,
            CancelScope::DirectoryWatch(binding),
        )?;
        job.into_cancel_receipt(id)
    }

    /// The original clock holds its registration through the Store transition.
    pub fn cancel_alarm<'a>(
        &self,
        caller: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        job: &aw_control::SourceJobRef,
        key: &str,
        expected: Option<u64>,
    ) -> Result<aw_control::CancelReceipt> {
        let (id, job) = self.cancel_source(
            caller,
            origin.into(),
            job.as_str(),
            key,
            expected,
            CancelScope::Alarm,
        )?;
        job.into_cancel_receipt(id)
    }

    fn cancel_source(
        &self,
        caller: &PrincipalId,
        driver: crate::AgentStateOrigin<'_>,
        reference: &str,
        key: &str,
        expected: Option<u64>,
        scope: CancelScope<'_>,
    ) -> Result<(String, SourceJob)> {
        let origin = driver.reference;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if let CancelScope::DirectoryWatch(binding) = scope {
            changes::authorize_stream_in(&tx, caller, origin, reference, binding)?;
        }
        let fp = hash_parts(
            b"aw-source-cancel-v1",
            &[
                reference.as_bytes(),
                expected
                    .map(u64::to_be_bytes)
                    .as_ref()
                    .map_or(&[][..], |v| v.as_slice()),
            ],
        );
        let locator = make_locator(
            &tx,
            caller,
            origin,
            key,
            HostOperationKind::SourceCancel,
            fp,
        )?;
        if let CancelScope::Model(owner, _) = scope {
            if owner.session_id() != locator.target_session
                || owner.branch_id() != locator.target_branch
            {
                return Err(Error::Denied(
                    "source cancellation differs from the model Agent",
                ));
            }
        }
        if let Some(receipt) = existing(&tx, caller, origin, &locator)? {
            let HostOperationReceipt::SourceCancel { request_id, job } = receipt else {
                return Err(Error::Storage("invalid source cancellation receipt"));
            };
            if matches!(scope, CancelScope::Alarm) {
                job.require_original_alarm(caller, origin)?;
            }
            return Ok((request_id, job));
        }
        if let CancelScope::Model(owner, turn) = scope {
            let agent = agent_owner::AgentKey::new(owner.session_id(), owner.branch_id());
            if turn_observation::running_actor_in(&tx, agent, turn)? != *caller {
                return Err(Error::Denied(
                    "source cancellation differs from the active Turn actor",
                ));
            }
        }
        if driver.writer_epoch.is_some() {
            driver.authorize_in(&tx, caller)?;
        }
        let mut row = source_job_read_in(&tx, caller, origin, reference)?
            .ok_or(Error::Denied("source unavailable"))?;
        if matches!(scope, CancelScope::Alarm) {
            row.require_original_alarm(caller, origin)?;
            authorize_settlement(&tx, caller, origin, &row)?;
        } else {
            source_writer_in(&tx, caller, origin, &row.parent_turn_ref)?;
        }
        if expected.is_some_and(|v| v != row.version) {
            return Err(Error::Conflict("source Job version changed"));
        }
        settle(&tx, &mut row, caller, SourceJobState::Cancelled)?;
        db(tx.execute(
            "INSERT INTO durable_source_cancellations(request_id,job_ref) VALUES(?1,?2)",
            params![locator.request_id, reference],
        ))?;
        record_locator_in(&tx, &locator.target_session, caller, &locator)?;
        db(tx.commit())?;
        self.signal_event_wake();
        Ok((locator.request_id, row))
    }

    /// Earliest due time for the installed owner. Querying it never executes an Agent or changes a Job.
    pub fn source_clock_delay(
        &self,
        owner: &PrincipalId,
        origin: &str,
    ) -> Result<Option<std::time::Duration>> {
        let c = self.connection()?;
        let (s, b, _) = authorized_origin_in(&c, owner, origin)?;
        agent_owner::authorize_permission(
            &c,
            owner,
            agent_owner::AgentKey::new(&s, &b),
            AgentPermission::Control,
        )?;
        if agent_owner::lifecycle(&c, agent_owner::AgentKey::new(&s, &b))?.0 != "open" {
            return Ok(None);
        }
        let due: Option<i64> = db(c.query_row(
            "SELECT MIN(next_check_ms) FROM durable_source_jobs
             WHERE origin_ref=?1 AND state='waiting' AND next_check_ms IS NOT NULL",
            [origin],
            |r| r.get(0),
        ))?;
        Ok(due.map(|t| {
            std::time::Duration::from_millis(t.saturating_sub(crate::now() / 1000).max(0) as u64)
        }))
    }

    /// Original owner sweep. The trusted host supplies its identity; time is read at the Store.
    pub fn source_jobs_tick<'a>(
        &self,
        owner: &PrincipalId,
        driver: impl Into<crate::AgentStateOrigin<'a>>,
        limit: usize,
    ) -> Result<usize> {
        if !(1..=128).contains(&limit) {
            return Err(Error::Limit("source sweep requires 1..128 jobs"));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let driver = driver.into();
        let origin = driver.reference;
        let (s, b, _) = authorized_origin_in(&tx, owner, origin)?;
        agent_owner::authorize_permission(
            &tx,
            owner,
            agent_owner::AgentKey::new(&s, &b),
            AgentPermission::Control,
        )?;
        let writer = crate::workspace_writer::require_workspace_writer_for_session(&tx, &s)?;
        if let Some(epoch) = driver.writer_epoch {
            writer.require_epoch(epoch)?;
        }
        if agent_owner::lifecycle(&tx, agent_owner::AgentKey::new(&s, &b))?.0 != "open" {
            return Ok(0);
        }
        let refs = {
            let mut q = db(tx.prepare(
                "SELECT job_ref FROM durable_source_jobs
                 WHERE origin_ref=?1 AND state='waiting' AND next_check_ms<=?2 ORDER BY next_check_ms,job_ref LIMIT ?3"
            ))?;
            let rows = db(
                q.query_map(params![origin, crate::now() / 1000, limit], |r| {
                    r.get::<_, String>(0)
                }),
            )?;
            db(rows.collect::<rusqlite::Result<Vec<_>>>())?
        };
        let mut count = 0;
        for reference in refs {
            let mut row = row_in(&tx, &reference)?.ok_or(Error::Storage("source Job missing"))?;
            let creator = PrincipalId::new(&row.created_by)?;
            let terminal = match authorize_settlement(&tx, &creator, origin, &row) {
                Ok(()) => SourceJobState::Completed,
                Err(Error::Denied(_)) => SourceJobState::Cancelled,
                Err(Error::Conflict(_) | Error::Unavailable(_)) => {
                    // An inconclusive source retains its original deadline and
                    // authority. Move only its next evaluation out of this batch.
                    let retry_at = (crate::now() / 1000).saturating_add(30_000);
                    db(tx.execute(
                        "UPDATE durable_source_jobs SET next_check_ms=?1
                         WHERE job_ref=?2 AND state='waiting'",
                        params![retry_at, reference],
                    ))?;
                    continue;
                }
                Err(other) => return Err(other),
            };
            let actor = if terminal == SourceJobState::Cancelled {
                owner
            } else {
                &creator
            };
            settle(&tx, &mut row, actor, terminal)?;
            count += 1;
        }
        db(tx.commit())?;
        if count > 0 {
            self.signal_event_wake()
        }
        Ok(count)
    }

    /// Scheduler custody. These host-only rows include original grant evidence.
    pub fn pending_file_source_jobs<'a>(
        &self,
        owner: &PrincipalId,
        driver: impl Into<crate::AgentStateOrigin<'a>>,
        after_ref: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SourceJob>> {
        if !(1..=128).contains(&limit) {
            return Err(Error::Limit("source sweep requires 1..128 jobs"));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let driver = driver.into();
        let origin = driver.reference;
        let (s, b, _) = authorized_origin_in(&tx, owner, origin)?;
        agent_owner::authorize_permission(
            &tx,
            owner,
            agent_owner::AgentKey::new(&s, &b),
            AgentPermission::Control,
        )?;
        if agent_owner::lifecycle(&tx, agent_owner::AgentKey::new(&s, &b))?.0 != "open" {
            return Ok(Vec::new());
        }
        let writer = crate::workspace_writer::require_workspace_writer_for_session(&tx, &s)?;
        if let Some(epoch) = driver.writer_epoch {
            writer.require_epoch(epoch)?;
        }
        let mut q = db(tx.prepare(
            "SELECT job_ref FROM durable_source_jobs WHERE origin_ref=?1 AND state='waiting'
             AND source_binding IS NOT NULL AND writer_epoch=?4 AND job_ref>?2 ORDER BY job_ref LIMIT ?3",
        ))?;
        let refs = db(q.query_map(
            params![origin, after_ref.unwrap_or(""), limit, writer.writer_epoch],
            |r| r.get::<_, String>(0),
        ))?;
        refs.map(|r| row_in(&tx, &db(r)?)?.ok_or(Error::Storage("source Job missing")))
            .collect()
    }

    pub fn complete_file_source_job(
        &self,
        caller: &PrincipalId,
        origin: &str,
        reference: &str,
        binding: &[u8; 32],
    ) -> Result<SourceJob> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let mut row = source_job_read_in(&tx, caller, origin, reference)?
            .ok_or(Error::Denied("file source unavailable"))?;
        if row.created_by != caller.as_str() || row.source_binding.as_ref() != Some(binding) {
            return Err(Error::Denied("file source grant differs from registration"));
        }
        if !matches!(&row.condition, SourceCondition::File(_)) {
            return Err(Error::Denied("expected a one-shot file source"));
        }
        authorize_settlement(&tx, caller, origin, &row)?;
        settle(&tx, &mut row, caller, SourceJobState::Completed)?;
        db(tx.commit())?;
        self.signal_event_wake();
        Ok(row)
    }
}

#[cfg(test)]
mod tests;
