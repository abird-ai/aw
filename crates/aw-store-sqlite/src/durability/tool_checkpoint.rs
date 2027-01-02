//! Evidence for a refused model call after settled native file rounds.
//! Neither the opening request nor the attached transcript is a checkpoint.

use crate::{actor_admission, agent_owner::AgentKey, context, db, decode, json, Result};
use aw_agent_core::{
    journal::validate_tool_entry,
    runtime::{HostRuntime, SessionBinding},
    AccountOwner, AuthoritySegment, BillingOwner, CredentialCustody, Error, InvocationIdentity,
    InvocationRecord, JournalEntry, Outcome, Role, ToolEffect, TurnRecord as Turn,
};
use aw_agent_kernel::message::{ActorMessage, ContentType, Kind, TurnTarget};
use rusqlite::{Connection, OptionalExtension};
use std::num::NonZeroU64;

const UNVERIFIED: Error = Error::Denied("cannot verify the original post-Tool model request");

struct Round {
    input: crate::ActorInputFact,
    identity: InvocationIdentity,
    projection: [u8; 32],
}

/// Optional evidence must not prevent settlement of an ineligible Turn.
pub(crate) fn evidence(
    c: &Connection,
    run: &str,
    candidate: Option<&Turn>,
) -> Result<Option<[u8; 32]>> {
    match original(c, run, candidate) {
        Ok(round) => Ok(Some(round.projection)),
        Err(error @ (Error::StorageDetail(_) | Error::Conflict(crate::SQLITE_BUSY))) => Err(error),
        Err(_) => Ok(None),
    }
}

// An ordinal map alone loses duplicates and ordering. Match all complete
// admission/start/finish triples against the same original Input and identity.
fn invocation<'a>(
    entries: &'a [JournalEntry],
    ordinal: u32,
    segment: &AuthoritySegment,
    who: &InvocationIdentity,
) -> Result<(&'a str, &'a InvocationRecord)> {
    use JournalEntry::*;
    let [ModelInvocationAdmitted { admission }, InvocationStarted {
        ordinal: started,
        identity,
        tool_declarations,
    }, InvocationFinished { record }] = entries
    else {
        return Err(UNVERIFIED);
    };
    admission.validate()?;
    if admission.ordinal != ordinal
        || *started != ordinal
        || record.ordinal != ordinal
        || admission.authority_segment != segment.ordinal
        || admission.authority_fingerprint != segment.fingerprint
        || admission.identity != *who
        || identity != who
        || record.identity != *who
        || tool_declarations.is_none_or(|d| d.count == 0)
        || admission.tool_declarations != *tool_declarations
        || record.tool_declarations != *tool_declarations
    {
        return Err(UNVERIFIED);
    }
    Ok((&admission.invocation_id, record))
}

// A control is context only when the journal, private Send and saved User
// message agree. Settlement precedes finalization; a new claim must see Applied.
fn verify_steers(
    c: &Connection,
    run: &str,
    input: &crate::ActorInputFact,
    identity: &InvocationIdentity,
    updates: &[(usize, &AuthoritySegment)],
    result: Option<&Turn>,
    visible: &mut Vec<aw_agent_core::Message>,
) -> Result<()> {
    use crate::AuthoritySteerState::{Accepted, Applied};
    use sha2::Digest;
    let a = &input.admission;
    let agent = AgentKey::new(&a.session_id, &a.branch_id);
    let mut facts = crate::actor_authority_steer::current_for_turn_in(c, agent.session, a.turn_id)?;
    if facts.len() != updates.len() {
        return Err(UNVERIFIED);
    }
    let mut query = db(c.prepare_cached(
        "SELECT message_index,actor FROM run_input_attribution WHERE run_id=?1 AND message_index<>0",
    ))?;
    let mut rows = db(query.query([run]))?;
    while let Some(row) = db(rows.next())? {
        let index: usize = db(row.get(0))?;
        if !updates.iter().any(|(i, _)| *i == index)
            || db(row.get::<_, Option<String>>(1))?.as_deref() != Some(identity.actor.as_str())
        {
            return Err(UNVERIFIED);
        }
    }
    if updates.is_empty() {
        return Ok(());
    }
    let target = format!(
        "{}/t:{}",
        crate::agent_owner::canonical_ref(c, agent)?,
        a.turn_id
    );
    for &(index, segment) in updates {
        segment.validate()?;
        let fact = facts.remove(&segment.boundary_id).ok_or(UNVERIFIED)?;
        let req = &fact.request;
        if !matches!(
            segment.boundary,
            aw_agent_core::AuthorityBoundaryKind::Steer
                | aw_agent_core::AuthorityBoundaryKind::Interrupt
        ) || req.session_id != a.session_id
            || req.branch_id != a.branch_id
            || req.writer_epoch != a.writer_epoch
            || req.canonical_target != target
            || req.participant.is_some()
            || !fact.matches_segment(segment)?
            || !(fact.state == Applied
                || (fact.state == Accepted && input.state != crate::InputAdmissionState::Settled))
            || crate::journal::native_control_editor_in(
                c,
                agent.session,
                agent.branch,
                a.turn_id,
                segment,
            )?
            .as_ref()
                != Some(&identity.actor)
        {
            return Err(UNVERIFIED);
        }
        // The pre-settlement write check has only the journal. Settlement and
        // admission also compare the entire attached trace, including this slot.
        if let Some(turn) = result {
            let saved = turn.context_messages.get(index).ok_or(UNVERIFIED)?;
            if fact.payload_sha256
                != format!("{:x}", sha2::Sha256::digest(saved.content.as_bytes()))
            {
                return Err(UNVERIFIED);
            }
            visible.insert(
                index,
                aw_agent_core::Message::text(
                    a.turn_id * 1024 + index as u64,
                    Role::User,
                    &saved.content,
                ),
            );
        }
    }
    Ok(())
}

// Consume exactly one proposal. Reads may have a wave of intents followed
// by receipts in proposal order. No missing intent, partial wave, or write overlap.
fn tool_batch<'a>(
    journal: &'a [JournalEntry],
    steps: &mut &'a [JournalEntry],
    calls: &[aw_agent_core::ToolCall],
    records: &mut Vec<&'a aw_agent_core::ToolRecord>,
) -> Result<Option<&'a AuthoritySegment>> {
    use JournalEntry::*;
    if records.len() + calls.len() > aw_agent_kernel::turn::MAX_CALLS as usize {
        return Err(UNVERIFIED);
    }
    let consume = |steps: &mut &'a [JournalEntry]| -> Result<&'a JournalEntry> {
        let (event, tail) = steps.split_first().ok_or(UNVERIFIED)?;
        validate_tool_entry(&journal[..journal.len() - steps.len()], event)?;
        *steps = tail;
        Ok(event)
    };
    // A control before the first intent cancels the entire proposal.
    if let [AuthoritySegmentStarted { segment }, rest @ ..] = *steps {
        *steps = rest;
        for call in calls {
            let ToolDenied { record } = consume(steps)? else {
                return Err(UNVERIFIED);
            };
            if record.call != *call {
                return Err(UNVERIFIED);
            }
            records.push(record);
        }
        return Ok(Some(segment));
    }

    let mut pending = calls;
    while !pending.is_empty() {
        let width = steps
            .iter()
            .take_while(|e| matches!(e, ToolStarted { .. }))
            .count();
        if width == 0 || width > pending.len() {
            return Err(UNVERIFIED);
        }
        let (wave, rest) = pending.split_at(width);
        for call in wave {
            let ToolStarted {
                record,
                source: Some(source),
            } = consume(steps)?
            else {
                return Err(UNVERIFIED);
            };
            if record.call != *call
                || !source.is_trusted_host()
                || source.claim_route.is_some()
                || (width > 1
                    && (record.effect != ToolEffect::Read
                        || call.arguments.get("parallel").and_then(|v| v.as_bool()) != Some(true)))
            {
                return Err(UNVERIFIED);
            }
        }
        for call in wave {
            let ToolFinished { record } = consume(steps)? else {
                return Err(UNVERIFIED);
            };
            if record.call != *call {
                return Err(UNVERIFIED);
            }
            records.push(record);
        }
        pending = rest;
    }
    if let [AuthoritySegmentStarted { segment }, tail @ ..] = *steps {
        *steps = tail;
        return Ok(Some(segment));
    }
    Ok(None)
}

fn original(c: &Connection, run: &str, candidate: Option<&Turn>) -> Result<Round> {
    let mut query = db(c.prepare_cached(
        "SELECT s.id,r.branch_id,r.produced_from_head,r.produced_from_revision,r.turn_id,
                r.produced_from_writer_epoch,r.identity_json,json_extract(p.payload,'$.identity'),
                json_extract(p.payload,'$.prompt'),r.possible_effect,j.retry_projection,t.payload,j.ordinal
         FROM invocation_receipts j JOIN runs r ON r.id=j.run_id
         JOIN llm_operations o ON o.id=r.operation_id
         JOIN llm_attempts a ON a.operation_id=o.id AND a.run_id=r.id AND a.attempt_no=1
         JOIN sessions s ON s.id=r.session_id AND s.root_key=r.root_key AND s.owner=o.actor
         JOIN session_execution_targets x ON x.session_id=s.id AND x.target_kind='local'
         JOIN local_process_incarnations l ON l.process_id=r.owner_process_id
         JOIN run_harness h ON h.run_id=r.id AND h.revision IS NULL AND h.binding_revision=0
         JOIN nodes p ON p.id=r.prompt_node AND p.session_id=s.id AND p.kind='prompt'
         LEFT JOIN nodes t ON t.id=r.final_node AND t.session_id=s.id AND t.kind='turn'
         WHERE j.run_id=?1 AND j.ordinal>=2 AND typeof(j.retry_projection)='blob'
           AND j.state='received' AND j.identity_json=r.identity_json AND j.metadata_json IS NULL
           AND j.settled_tokens=0 AND j.settled_usd_micros=0 AND a.dispatch_state='provider_settled'
           AND NOT EXISTS(SELECT 1 FROM invocation_receipts WHERE run_id=r.id AND ordinal>j.ordinal)
           AND r.attempt_no=1 AND r.startup_retry=0
           AND r.opening_retry_projection IS NULL
           AND r.event_input_delivery_id IS NULL AND r.event_causal_root IS NULL AND r.event_causal_parent_hop IS NULL
           AND r.owner_store_generation=1 AND l.store_generation=1 AND l.process_kind='owner_lock'
           AND l.store_id=(SELECT value FROM store_meta WHERE key='store_id')
           AND (SELECT value FROM store_meta WHERE key='restore_generation')='1'
           AND o.session_id=s.id AND o.origin_branch_id=r.branch_id AND o.prompt_node=p.id
           AND o.origin_head=r.produced_from_head AND o.origin_revision=r.produced_from_revision
           AND o.origin_writer_epoch=r.produced_from_writer_epoch AND o.identity_json=r.identity_json
           AND o.actor=json_extract(r.identity_json,'$.actor') AND o.routing_operation_id IS NULL
           AND p.parent_id=o.origin_head AND p.actor=o.actor AND json_extract(p.payload,'$.turn_id')=r.turn_id
           AND json_type(p.payload,'$.has_input_media') IS NULL AND r.turn_id<(1 << 42)
           AND ((r.status='running' AND r.final_node IS NULL) OR
                (r.status='failed' AND t.parent_id=p.id AND t.actor=o.actor))
           AND NOT EXISTS(SELECT 1 FROM runs WHERE operation_id=o.id AND attempt_no<>1)
           AND NOT EXISTS(SELECT 1 FROM llm_attempts WHERE operation_id=o.id AND attempt_no<>1)
           AND ((r.possible_effect=0 AND NOT EXISTS(SELECT 1 FROM hazards WHERE run_id=r.id))
             OR (r.possible_effect=1 AND EXISTS(SELECT 1 FROM hazards WHERE run_id=r.id AND session_id=s.id
                  AND root_key=r.root_key AND state=CASE WHEN r.status='running' THEN 'running' ELSE 'settled' END)))
           AND NOT EXISTS(SELECT 1 FROM web_requests WHERE native_run_id=r.id)
           AND NOT EXISTS(SELECT 1 FROM pipeline_step_attempts WHERE native_run_id=r.id)
           AND NOT EXISTS(SELECT 1 FROM remote_session_origins WHERE session_id=s.id)
           AND NOT EXISTS(SELECT 1 FROM subagent_sessions WHERE child_session_id=s.id)
           AND NOT EXISTS(SELECT 1 FROM delegation_roots WHERE root_session_id=s.id
                          AND root_branch_id=r.branch_id AND root_turn_id=r.turn_id)
           AND NOT EXISTS(SELECT 1 FROM commit_log WHERE entity_type='run' AND entity_id=r.id
                          AND kind='actor.queue.run_admitted')",
    ))?;
    let mut rows = db(query.query([run]))?;
    let row = db(rows.next())?.ok_or(UNVERIFIED)?;
    let text = |index: usize| db(row.get_ref(index))?.as_str().map_err(|_| UNVERIFIED);
    let session = text(0)?;
    let branch = text(1)?;
    let turn: u64 = db(row.get(4))?;
    let epoch = db(row.get(5))?;
    let identity: InvocationIdentity = decode(text(6)?)?;
    let actor = &identity.actor;
    if identity != decode::<InvocationIdentity>(text(7)?)?
        || !matches!(&identity.account_owner, AccountOwner::User(owner) if owner == actor)
        || !matches!(&identity.payer, BillingOwner::User(payer) if payer == actor)
        || !matches!(&identity.credential_custody, CredentialCustody::UserDevice(site) if site == "local")
        || identity.inference_executor != "local"
        || identity.credential_version.is_some()
        || identity.grant_revision == 0
    {
        return Err(UNVERIFIED);
    }
    actor_admission::authorize_input_options(c, session, actor)?;
    let prompt = text(8)?;
    let admission = actor_admission::source_dispatch_in(
        c,
        session,
        branch,
        text(2)?,
        db(row.get(3))?,
        turn,
        epoch,
        prompt,
        false,
    )?;
    admission.validate()?;
    let input =
        actor_admission::current_in(c, session, &admission.request_id)?.ok_or(UNVERIFIED)?;
    if input.admission != admission
        || admission.session_id != session
        || admission.sender != admission.target
        || admission.request_id.starts_with("qi_")
        || input.web.is_some()
        || admission.participant.is_some()
        || input.sponsorship.is_some()
    {
        return Err(UNVERIFIED);
    }
    let receiver = admission.target.parse().map_err(|_| UNVERIFIED)?;
    let binding = SessionBinding::from_trusted_host(session, NonZeroU64::new(epoch))?;
    let message = ActorMessage {
        id: admission.message_id,
        source_sequence: admission.message_id,
        from: receiver,
        to: receiver,
        kind: Kind::Input,
        turn: TurnTarget::Exact(turn),
        priority: admission.priority,
        payload: prompt.to_owned(),
        content_type: ContentType::Text,
    };
    let expected =
        HostRuntime::initial_authority_segment(actor, receiver, &binding, &message, turn, None)?;
    let attempts: u32 = db(row.get(12))?;
    if !(2..=aw_agent_core::MAX_PROVIDER_ATTEMPTS_PER_TURN).contains(&attempts) {
        return Err(UNVERIFIED);
    }
    // Initial authority, one admission/start/finish per call to the model,
    // one Assistant and at most one steer per batch, two events per Tool.
    let bound = 5 * attempts + 2 * aw_agent_kernel::turn::MAX_CALLS;
    let mut journal = db(c.prepare_cached(
        "SELECT payload,seq,kind FROM run_events WHERE run_id=?1 ORDER BY seq LIMIT ?2",
    ))?;
    let mut entries = db(journal.query(rusqlite::params![run, bound + 1]))?;
    let mut events = Vec::new();
    while let Some(entry) = db(entries.next())? {
        if events.len() == bound as usize {
            return Err(UNVERIFIED);
        }
        events.push(crate::journal::sequenced_journal_row(entry)?.1);
    }
    use JournalEntry::*;
    let [AuthoritySegmentStarted { segment }, trace @ ..] = events.as_slice() else {
        return Err(UNVERIFIED);
    };
    if segment != &expected || trace.len() < 3 {
        return Err(UNVERIFIED);
    }
    let (mut steps, last) = trace.split_at(trace.len() - 3);
    let mut active = segment;
    let mut updates = Vec::new();
    let mut ids = Vec::new();
    let mut invocations = Vec::with_capacity(attempts as usize);
    let mut records = Vec::new();
    let mut visible = vec![aw_agent_core::Message::text(
        turn * 1024,
        Role::User,
        prompt,
    )];
    let mut progress = String::new();
    let mut wrote = false;
    let mut receipt = db(c.prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM invocation_receipts WHERE run_id=?1 AND ordinal=?2
         AND identity_json=?3 AND state='received' AND metadata_json IS ?4
         AND (?4 IS NOT NULL OR (settled_tokens=0 AND settled_usd_micros=0)))",
    ))?;
    for ordinal in 1..attempts {
        let (triple, tail) = steps.split_at_checked(3).ok_or(UNVERIFIED)?;
        let (id, response) = invocation(triple, ordinal, active, &identity)?;
        let received: bool = db(receipt.query_row(
            rusqlite::params![
                run,
                ordinal,
                text(6)?,
                response.meta.as_ref().map(json).transpose()?
            ],
            |r| r.get(0),
        ))?;
        if ids.contains(&id) || !received {
            return Err(UNVERIFIED);
        }
        ids.push(id);
        invocations.push(response);
        // A fast retry consumes a provider ordinal but no Assistant or Tool.
        if response.outcome == "not_dispatched" && response.meta.is_none() {
            steps = tail;
            continue;
        }
        let [Assistant { message: assistant }, tail @ ..] = tail else {
            return Err(UNVERIFIED);
        };
        if response.outcome != "response_received"
            || !response
                .meta
                .as_ref()
                .is_some_and(|m| matches!(m.finish_reason.as_str(), "tool_calls" | "stop"))
            || assistant.role != Role::Assistant
            || assistant.id != turn * 1024 + (visible.len() + updates.len()) as u64
            || assistant.name.is_some()
            || assistant.tool_call_id.is_some()
            || assistant.tool_calls.is_empty()
        {
            return Err(UNVERIFIED);
        }
        visible.push(assistant.clone());
        progress.push_str(&assistant.content);
        if !progress.is_empty() {
            progress.push_str("\n\n");
        }
        steps = tail;
        let prior = records.len();
        let superseded = matches!(steps.first(), Some(AuthoritySegmentStarted { .. }));
        let update = tool_batch(
            &events[..events.len() - 3],
            &mut steps,
            &assistant.tool_calls,
            &mut records,
        )?;
        for record in &records[prior..] {
            let output = record.checkpoint_output(superseded).ok_or(UNVERIFIED)?;
            output.validate()?;
            wrote |= !superseded && record.effect == ToolEffect::Write;
            let mut result = aw_agent_core::Message::text(
                turn * 1024 + (visible.len() + updates.len()) as u64,
                Role::Tool,
                output.model_content(),
            );
            result.tool_call_id = Some(record.call.id.clone());
            result.name = Some(record.call.name.clone());
            visible.push(result);
        }
        if let Some(next) = update {
            if next.ordinal != active.ordinal + 1 {
                return Err(UNVERIFIED);
            }
            active = next;
            updates.push((visible.len() + updates.len(), next));
        }
    }
    let (id, refusal) = invocation(last, attempts, active, &identity)?;
    if ids.contains(&id)
        || refusal.outcome != "not_dispatched"
        || refusal.meta.is_some()
        || invocations
            .iter()
            .any(|i| i.tool_declarations != refusal.tool_declarations)
        || records.is_empty()
        || !steps.is_empty()
        || wrote != db(row.get::<_, bool>(9))?
    {
        return Err(UNVERIFIED);
    }
    // Never substitute a Tool receipt for a redacted or absent projection.
    let attached = db(row.get_ref(11))?
        .as_str_or_null()
        .map_err(|_| UNVERIFIED)?
        .map(decode::<Turn>)
        .transpose()?;
    let result = attached.as_ref().or(candidate);
    verify_steers(c, run, &input, &identity, &updates, result, &mut visible)?;
    if let Some(result) = result {
        let meta = invocations
            .iter()
            .rev()
            .find_map(|record| record.meta.as_ref());
        if result.id != turn
            || result.actor.as_ref() != Some(actor)
            || result.outcome != Outcome::Failed
            || result.needs_reconciliation
            || result.model != identity.model
            || result.profile != identity.account_id
            || result.prompt != message.payload
            || result.answer != progress
            || result.meta.as_ref() != meta
        {
            return Err(UNVERIFIED);
        }
        invocations.push(refusal);
        if json(&result.invocations)? != json(&invocations)?
            || json(&result.tool_records)? != json(&records)?
            || json(&result.context_messages)? != json(&visible)?
        {
            return Err(UNVERIFIED);
        }
    }
    Ok(Round {
        input,
        identity,
        projection: db(row.get(10))?,
    })
}

/// Recheck in the caller's snapshot, including at admission. No claim or dispatch.
pub(crate) fn require_in(c: &Connection, operation: &str, projection: &[u8; 32]) -> Result<u64> {
    let run: String = db(c.query_row(
        "SELECT r.id FROM runs r JOIN llm_operations o ON o.id=r.operation_id
         JOIN llm_attempts a ON a.run_id=r.id JOIN sessions s ON s.id=r.session_id
         JOIN branches b ON b.session_id=s.id AND b.id=r.branch_id
         WHERE o.id=?1 AND r.attempt_no=1 AND r.status='failed' AND r.ended_at IS NOT NULL
           AND r.attach_status='attached' AND r.final_node=b.head AND b.active_run IS NULL
           AND b.revision=r.produced_from_revision+2 AND s.next_turn=r.turn_id+1
           AND a.outcome='failed' AND a.settled_at IS NOT NULL AND o.settled_at IS NOT NULL
           AND o.state IN ('failed','retry_scheduled')
           AND NOT EXISTS(SELECT 1 FROM runs WHERE root_key=r.root_key AND status='running')
           AND NOT EXISTS(SELECT 1 FROM local_coordination_leases WHERE holder_process_id=r.owner_process_id
                          AND scope_kind='execution' AND run_id=r.id AND state IN ('active','hazard'))
           AND NOT EXISTS(SELECT 1 FROM context_pending WHERE session_id=s.id AND branch_id=b.id AND state='pending')
           AND NOT EXISTS(SELECT 1 FROM node_dependencies WHERE node_id=r.final_node)
           AND NOT EXISTS(SELECT 1 FROM context_operations x JOIN context_plans p ON p.id=x.plan_id
                          WHERE p.target_session=s.id AND x.turn_id=r.turn_id)
           AND NOT EXISTS(SELECT 1 FROM audit WHERE session_id=s.id AND action='actor.authority_steer'
                          AND json_extract(data_json,'$.state')='unknown')
           AND NOT EXISTS(WITH RECURSIVE path(id) AS (
               SELECT r.produced_from_head UNION ALL SELECT n.parent_id FROM nodes n JOIN path ON n.id=path.id
           ) SELECT 1 FROM path JOIN nodes n USING(id) WHERE n.kind NOT IN ('root','prompt','turn'))",
        [operation], |row| row.get(0),
    ).optional())?.ok_or(UNVERIFIED)?;
    let round = original(c, &run, None)?;
    let input = &round.input.admission;
    let agent = AgentKey::new(&input.session_id, &input.branch_id);
    let actor = &round.identity.actor;
    if round.projection != *projection || round.input.state != crate::InputAdmissionState::Settled {
        return Err(UNVERIFIED);
    }
    actor_admission::require_owner_epoch_in(c, actor, agent.session, input.writer_epoch)?;
    super::require_retry_admission_in(c, actor, agent.session, operation)?;
    let branch = crate::idle_agent_branch_in(c, actor, agent.session, agent.branch)?;
    let session = crate::session_in(c, agent.session)?;
    if session.imported
        || crate::session_archived_in(
            c,
            agent.session,
            &crate::session_owner_user(c, agent.session)?,
        )?
        || context::needs_reconciliation_in(c, &session)?
        || !super::retry_history_is_local_in(c, agent.session, agent.branch)?
    {
        return Err(UNVERIFIED);
    }
    super::require_empty_retry_projections_in(c, agent.session, operation)?;
    crate::actor_queue::require_retry_slot_in(c, agent.session, session.next_turn)?;
    // At Run admission the foreground driver has already dispatched the
    // retry Input. It is not a Queue claim. Never admit a competing Input.
    if let Some(fact) = actor_admission::one_unsettled_in(c, agent.session, None)? {
        let next = &fact.admission;
        if fact.state != crate::InputAdmissionState::Dispatching
            || fact.web.is_some()
            || fact.sponsorship.is_some()
            || next.participant.is_some()
            || next.session_id != agent.session
            || next.branch_id != agent.branch
            || next.branch_head != branch.head
            || next.branch_revision != branch.revision
            || next.turn_id != session.next_turn
            || next.writer_epoch != input.writer_epoch
            || next.payload_sha256 != input.payload_sha256
            || next.sender != next.target
            || !crate::is_sha256_id(&next.request_id, "ui_")
        {
            return Err(Error::Conflict("competing Actor Input at Tool retry"));
        }
    }
    if crate::actor_control::has_current_matching_in(c, agent.session, |fact| {
        fact.state.needs_inspection() || fact.admission.turn_id == input.turn_id
    })? {
        return Err(Error::Conflict("inspect Actor controls before Tool retry"));
    }
    crate::actor_authority_steer::require_close_boundary_in(c, agent)?;
    crate::job_exposure::require_settled_in(c, agent)?;
    crate::sandbox_owner::require_released_in(c, agent)?;
    crate::resources::project::require_active_agent_project(c, agent)?;
    crate::harness_binding::current_constraint_in(c, actor, agent.session, agent.branch)?
        .require_prepared(None)?;
    context::authorize_node(c, agent.session, &input.branch_head, actor)?;
    context::authorize_model_context(c, agent.session, &branch, &round.identity)?;
    Ok(input.turn_id)
}
