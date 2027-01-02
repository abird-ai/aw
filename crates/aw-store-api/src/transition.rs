//! Checked operations over one authorized, ordered run. Supply facts under the
//! owner's lock / transaction. Success is neither authority nor a commit.
use aw_agent_core::{
    journal::InvocationTerminal, AuthoritySegment, Error, InvocationIdentity, JournalEntry,
    PrincipalId, Result, ToolDeclarationEvidence, TurnRecord as Turn, TurnStart,
};

/// A managed provider start must consume its current admission, not a
/// similarly numbered attempt from an earlier authority segment.
pub fn current_segment<'a>(
    prior: &'a [JournalEntry],
    ordinal: u32,
    identity: &InvocationIdentity,
    tools: Option<&ToolDeclarationEvidence>,
) -> Result<Option<&'a AuthoritySegment>> {
    let mut admission = None;
    for fact in prior.iter().rev() {
        match fact {
            JournalEntry::ModelInvocationAdmitted {
                admission: candidate,
            } if candidate.ordinal == ordinal => {
                if admission.is_some() {
                    return Err(Error::Denied("duplicate ModelInvocationAdmission"));
                }
                admission = Some(candidate);
            }
            JournalEntry::AuthoritySegmentStarted { segment } => {
                let admission = admission.ok_or(Error::Denied(
                    "segmented provider invocation lacks ModelInvocationAdmission",
                ))?;
                if &admission.identity != identity
                    || admission.tool_declarations.as_ref() != tools
                    || admission.authority_segment != segment.ordinal
                    || admission.authority_fingerprint != segment.fingerprint
                {
                    return Err(Error::Denied(
                        "provider invocation differs from its current AuthoritySegment admission",
                    ));
                }
                return Ok(Some(segment));
            }
            _ => {}
        }
    }
    if admission.is_some() {
        return Err(Error::Denied("invocation admission lacks AuthoritySegment"));
    }
    Ok(None)
}

pub fn entry_tool_declarations(
    entry: &JournalEntry,
) -> Option<&aw_agent_core::ToolDeclarationEvidence> {
    match entry {
        JournalEntry::ModelInvocationAdmitted { admission } => admission.tool_declarations.as_ref(),
        JournalEntry::InvocationStarted {
            tool_declarations, ..
        } => tool_declarations.as_ref(),
        JournalEntry::InvocationFinished { record } => record.tool_declarations.as_ref(),
        _ => None,
    }
}

pub fn validate_entry_tool_declarations(
    entries: &[JournalEntry],
    entry: &JournalEntry,
) -> Result<()> {
    if let Some(evidence) = entry_tool_declarations(entry) {
        evidence.validate()?;
    }
    match entry {
        JournalEntry::InvocationStarted {
            ordinal,
            identity,
            tool_declarations,
        } => {
            let admission = entries.iter().find_map(|entry| match entry {
                JournalEntry::ModelInvocationAdmitted { admission }
                    if admission.ordinal == *ordinal =>
                {
                    Some(admission)
                }
                _ => None,
            });
            if admission.is_some_and(|admission| {
                (admission.tool_declarations.is_some() || tool_declarations.is_some())
                    && (admission.identity != *identity
                        || admission.tool_declarations != *tool_declarations)
            }) {
                return Err(Error::Storage("Tool declarations differ from admission"));
            }
        }
        JournalEntry::InvocationFinished { record } => {
            let started = entries.iter().find_map(|entry| match entry {
                JournalEntry::InvocationStarted {
                    ordinal,
                    identity,
                    tool_declarations,
                } if *ordinal == record.ordinal => Some((identity, tool_declarations)),
                _ => None,
            });
            if (record.tool_declarations.is_some()
                || started.is_some_and(|(_, tools)| tools.is_some()))
                && !started.is_some_and(|(identity, tools)| {
                    identity == &record.identity && tools == &record.tool_declarations
                })
            {
                return Err(Error::Storage(
                    "Tool declarations differ from original intent",
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

pub fn validate_tool_declarations(entries: &[JournalEntry], turn: &Turn) -> Result<()> {
    if !entries
        .iter()
        .any(|entry| entry_tool_declarations(entry).is_some())
        && !turn
            .invocations
            .iter()
            .any(|record| record.tool_declarations.is_some())
    {
        return Ok(());
    }
    let started = entries
        .iter()
        .filter_map(|entry| match entry {
            JournalEntry::InvocationStarted {
                ordinal,
                identity,
                tool_declarations,
            } => Some((*ordinal, identity, tool_declarations)),
            _ => None,
        })
        .collect::<Vec<_>>();
    if started.len() != turn.invocations.len()
        || !started
            .iter()
            .zip(&turn.invocations)
            .all(|((ordinal, identity, tools), record)| {
                *ordinal == record.ordinal
                    && *identity == &record.identity
                    && *tools == &record.tool_declarations
            })
    {
        return Err(Error::Storage(
            "final Tool declaration evidence differs from original intent",
        ));
    }
    Ok(())
}

pub fn validate_finished(start: &TurnStart, turn: &Turn) -> Result<()> {
    if turn.id != start.turn_id
        || turn.prompt != start.prompt
        || turn.actor.as_ref() != Some(&start.identity.actor)
        || turn.model != start.identity.model
        || turn.profile != start.identity.account_id
    {
        return Err(Error::Storage("final turn differs from admitted intent"));
    }
    if turn.answer.len() > aw_agent_core::limits::MAX_OUTPUT_BYTES {
        return Err(Error::Limit("turn answer exceeds output bound"));
    }
    Ok(())
}

pub fn next_invocation_ordinal(entries: &[JournalEntry]) -> Option<u32> {
    let mut next = 1u32;
    let mut open = None;
    for entry in entries {
        match entry {
            JournalEntry::InvocationStarted {
                ordinal,
                identity,
                tool_declarations,
            } => {
                if *ordinal != next || open.is_some() {
                    return None;
                }
                open = Some((identity, tool_declarations));
            }
            JournalEntry::InvocationFinished { record } => {
                if record.ordinal != next
                    || open.take()? != (&record.identity, &record.tool_declarations)
                    || InvocationTerminal::from_record(record).ok()? == InvocationTerminal::Unknown
                {
                    return None;
                }
                next = next.checked_add(1)?;
            }
            _ => {}
        }
    }
    open.is_none().then_some(next)
}

/// Plain, single-principal profile. Richer profiles also enforce their own
/// source routes, retry, writer, sponsorship and current ACL predicates.
pub fn validate_entry(
    owner: &PrincipalId,
    entries: &[JournalEntry],
    entry: &JournalEntry,
) -> Result<()> {
    if entries.len() >= 512 {
        return Err(Error::Limit("journal entry limit"));
    }
    validate_entry_tool_declarations(entries, entry)?;
    // The shared validator owns Tool admission/settlement and prevents
    // other journal work while an authored child is open.
    aw_agent_core::journal::validate_tool_entry(entries, entry).map_err(|error| {
        if matches!(entry, JournalEntry::ToolFinished { .. }) {
            Error::Storage("tool result lacks exact unique durable effect intent")
        } else {
            error
        }
    })?;
    match entry {
        JournalEntry::AuthoritySegmentStarted { segment } => {
            segment.validate()?;
            let unfinished_provider = next_invocation_ordinal(entries).is_none();
            let mut open_tools = std::collections::BTreeSet::<String>::new();
            for event in entries {
                match event {
                    JournalEntry::ToolStarted { record, .. } => {
                        open_tools.insert(record.call.id.clone());
                    }
                    JournalEntry::ToolFinished { record } => {
                        open_tools.remove(&record.call.id);
                    }
                    _ => {}
                }
            }
            if unfinished_provider || !open_tools.is_empty() {
                return Err(Error::Conflict(
                    "AuthoritySegment may advance only at a settled provider/tool boundary",
                ));
            }
            let prior = entries.iter().filter_map(|entry| match entry {
                JournalEntry::AuthoritySegmentStarted { segment } => Some(segment),
                _ => None,
            });
            let mut last = 0u32;
            for existing in prior {
                if existing.boundary_id == segment.boundary_id
                    || existing.fingerprint == segment.fingerprint
                {
                    return Err(Error::Denied(
                        "AuthoritySegment boundary was already journaled",
                    ));
                }
                last = last.max(existing.ordinal);
            }
            if segment.ordinal != last.saturating_add(1) {
                return Err(Error::Denied(
                    "AuthoritySegment ordinal must advance exactly once",
                ));
            }
        }
        JournalEntry::ModelInvocationAdmitted { admission } => {
            admission.validate()?;
            if admission.identity.actor != *owner {
                return Err(Error::Denied(
                    "ModelInvocationAdmission actor differs from Session owner",
                ));
            }
            let latest = entries
                .iter()
                .rev()
                .find_map(|entry| match entry {
                    JournalEntry::AuthoritySegmentStarted { segment } => Some(segment),
                    _ => None,
                })
                .ok_or(Error::Denied(
                    "ModelInvocationAdmission requires an AuthoritySegment",
                ))?;
            if admission.authority_segment != latest.ordinal
                || admission.authority_fingerprint != latest.fingerprint
            {
                return Err(Error::Denied(
                    "ModelInvocationAdmission is not bound to current AuthoritySegment",
                ));
            }
            if entries.iter().any(|entry| {
                matches!(
                    entry,
                    JournalEntry::ModelInvocationAdmitted { admission: prior }
                        if prior.ordinal == admission.ordinal
                            || prior.invocation_id == admission.invocation_id
                )
            }) {
                return Err(Error::Denied(
                    "ModelInvocationAdmission identity already used",
                ));
            }
            if next_invocation_ordinal(entries) != Some(admission.ordinal) {
                return Err(Error::Denied(
                    "ModelInvocationAdmission overlaps or skips a provider attempt",
                ));
            }
        }
        JournalEntry::InvocationStarted {
            ordinal,
            identity,
            tool_declarations,
        } => {
            if !(1..=aw_agent_core::MAX_PROVIDER_ATTEMPTS_PER_TURN).contains(ordinal)
                || identity.actor != *owner
                || next_invocation_ordinal(entries) != Some(*ordinal)
            {
                return Err(Error::Denied("invalid invocation identity/ordinal"));
            }
            current_segment(entries, *ordinal, identity, tool_declarations.as_ref())?;
        }
        JournalEntry::InvocationFinished { record } => {
            InvocationTerminal::from_record(record)?;
            let latest = entries.iter().rev().find(|prior| {
                matches!(
                    prior,
                    JournalEntry::InvocationStarted { .. }
                        | JournalEntry::InvocationFinished { .. }
                )
            });
            if !matches!(latest,
                Some(JournalEntry::InvocationStarted { ordinal, identity, tool_declarations })
                    if *ordinal == record.ordinal && identity == &record.identity
                        && tool_declarations == &record.tool_declarations
            ) {
                return Err(Error::Storage(
                    "invocation result has no durable start intent",
                ));
            }
        }
        JournalEntry::Assistant { message } => {
            if message.role != aw_agent_core::Role::Assistant || message.provider_context.is_some()
            {
                return Err(Error::Denied("invalid durable Assistant record"));
            }
        }
        JournalEntry::ToolDenied { .. } | JournalEntry::ToolRevised { .. } => {}
        JournalEntry::ToolStarted { source, .. } => {
            if source
                .as_ref()
                .is_some_and(|source| source.claim_route.is_some())
            {
                return Err(Error::Denied(
                    "claim route evidence belongs to the original source journal",
                ));
            }
        }
        JournalEntry::ToolFinished { .. } => {}
    }

    Ok(())
}

pub fn validate_title(title: &str) -> Result<()> {
    if title.trim().is_empty()
        || title.len() > 160
        || title.chars().any(|c| c.is_control() && !matches!(c, '\t'))
    {
        return Err(Error::Config(
            "session title needs 1..160 printable bytes".into(),
        ));
    }
    Ok(())
}

pub fn validate_binding(binding: &crate::SessionBinding) -> Result<()> {
    if !binding.working_directory.is_absolute() || !binding.tool_root.is_absolute() {
        return Err(Error::Config(
            "stored execution paths must be absolute".into(),
        ));
    }
    if binding.system_prompt.len() > aw_agent_core::limits::MAX_PROMPT_BYTES {
        return Err(Error::Limit("system prompt too large"));
    }
    for value in [&binding.profile_hint, &binding.model_hint] {
        if value.is_empty() || value.len() > 256 || value.chars().any(char::is_control) {
            return Err(Error::Config("invalid profile/model hint".into()));
        }
    }
    if binding.destination_fingerprint.len() != 64
        || !binding
            .destination_fingerprint
            .bytes()
            .all(|b| b.is_ascii_hexdigit())
    {
        return Err(Error::Config("invalid destination fingerprint".into()));
    }
    Ok(())
}

/// New plain journal settlements (not a migration of historical records).
/// Compare the entire original ordered ledger, not just the last Tool result.
pub fn validate_settlement(
    start: &TurnStart,
    entries: Vec<JournalEntry>,
    turn: &Turn,
) -> Result<bool> {
    let receipts = settlement_receipts(start, entries, turn)?;
    Ok(turn.needs_reconciliation || receipts.has_unfinished_effect)
}

/// Project committed receipts for inspection under the same checks used
/// before settlement. Source custody and disclosure remain with the owner.
pub fn settlement_receipts(
    start: &TurnStart,
    entries: Vec<JournalEntry>,
    turn: &Turn,
) -> Result<aw_agent_core::journal::OriginalRunReceipts> {
    validate_finished(start, turn)?;
    validate_tool_declarations(&entries, turn)?;
    turn.validate_authored_tools()?;
    let receipts = aw_agent_core::journal::project_run_receipts(entries.into_iter().map(Ok))?;
    if receipts.invocations != turn.invocations
        || receipts.tool_records != turn.tool_records
        || (turn.outcome == aw_agent_core::Outcome::Completed && receipts.has_unfinished_effect)
    {
        return Err(Error::Denied("Turn differs from original receipts"));
    }
    Ok(receipts)
}
