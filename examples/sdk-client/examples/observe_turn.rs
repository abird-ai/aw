//! Create a private child or submit, recover and observe an Input on the running Linux owner.
#[cfg(target_os = "linux")]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;

    use aw_client::{
        contracts::{
            AgentRef, CancelJobRequest, DiffHarnessRequest, GetJobRequest, HarnessRevisionRef,
            JobSnapshot, JobSnapshotValue, ListHarnessesRequest, ListTurnsRequest, OperationKey,
            OperationView, TurnRef,
        },
        AgentSpec, Client, DeriveHarnessRequest, HarnessChanges, RunWait,
    };

    const USAGE: &str = "observe_turn SOCKET AGENT_REF [AFTER [WAIT_MS] | --active-turn | --turn-history LIMIT [CURSOR] [--max-pages N] | --child-history CREATE_KEY LIMIT [CURSOR] [--max-pages N] | --send KEY TEXT | --resume-run KEY | --create-agent KEY TITLE [--harness REV] [TASK] | --prepare-skill KEY BASE_REV NAME [TOOL ...] | --recover-prepare KEY | --list-candidates LIMIT [AFTER] | --get-candidate PREPARE_KEY | --diff-candidates BEFORE_REV AFTER_REV | --recover-create KEY | --observe-child CREATE_KEY [AFTER [WAIT_MS]] | --operation KEY | --activate-child CREATE_KEY ACTIVATION_KEY EXPECTED_BINDING REV | --send-child CREATE_KEY SEND_KEY TEXT | --resume-child CREATE_KEY [SEND_KEY] | --cancel-child CREATE_KEY [SEND_KEY] CANCEL_KEY]\n\
                         observe_turn SOCKET TURN_REF [AFTER [WAIT_MS] | --cancel KEY | --receipt KEY]";
    let mut args = std::env::args_os().skip(1);
    let socket = std::path::PathBuf::from(args.next().ok_or(USAGE)?);
    let reference = args.next().ok_or(USAGE)?;
    let reference = reference.to_str().ok_or(USAGE)?;
    let (origin, turn) = match AgentRef::new(reference) {
        Ok(agent) => (agent, None),
        Err(_) => {
            let turn = TurnRef::new(reference)?;
            (AgentRef::new(turn.agent_ref())?, Some(turn))
        }
    };
    let options = args
        .map(|s| s.into_string().map_err(|_| USAGE))
        .collect::<Result<Vec<_>, _>>()?;
    let socket = Client::connect(&socket).await?;
    let mut client = match options.as_slice() {
        [action, key, ..] if action == "--child-history" && turn.is_none() => {
            socket
                .into_control_for_child_history(&origin, &OperationKey::new(key)?)
                .await?
        }
        [action, creation, keys @ ..] if action == "--cancel-child" && turn.is_none() => {
            let send = match keys {
                [_] => None,
                [send, _] => Some(OperationKey::new(send)?),
                _ => return Err(USAGE.into()),
            };
            socket
                .into_control_for_child_cancel(
                    &origin,
                    &OperationKey::new(creation)?,
                    send.as_ref(),
                )
                .await?
        }
        [action, key] if action == "--resume-child" && turn.is_none() => {
            socket
                .into_control_for_creation(&origin, &OperationKey::new(key)?)
                .await?
        }
        [action, key, tail @ ..]
            if action == "--observe-child" && turn.is_none() && tail.len() <= 2 =>
        {
            socket
                .into_control_for_child_observation(&origin, &OperationKey::new(key)?)
                .await?
        }
        [action, creation, _, _, _] if action == "--activate-child" && turn.is_none() => {
            socket
                .into_control_for_child_harness(&origin, &OperationKey::new(creation)?)
                .await?
        }
        [action, creation, _, _] if action == "--send-child" && turn.is_none() => {
            socket
                .into_control_for_child(&origin, &OperationKey::new(creation)?, None)
                .await?
        }
        [action, creation, send] if action == "--resume-child" && turn.is_none() => {
            socket
                .into_control_for_child(
                    &origin,
                    &OperationKey::new(creation)?,
                    Some(&OperationKey::new(send)?),
                )
                .await?
        }
        _ => socket.into_control(&origin).await?,
    };
    let history = options
        .first()
        .is_some_and(|action| matches!(action.as_str(), "--turn-history" | "--child-history"));
    let result = match (turn, options.as_slice()) {
        (None, [action, key, title, args @ ..]) if action == "--create-agent" => {
            let mut spec = AgentSpec::new(title);
            let task = match args {
                [flag, revision, rest @ ..] if flag == "--harness" => {
                    spec = spec.harness(HarnessRevisionRef::new(revision)?);
                    rest
                }
                rest => rest,
            };
            spec.task = match task {
                [] => None,
                [text] => Some(text.clone()),
                _ => return Err(USAGE.into()),
            };
            let creation = client
                .agents()
                .create(&OperationKey::new(key)?, spec)
                .await?;
            serde_json::to_string(&creation.receipt)?
        }
        (None, [action, key])
            if matches!(action.as_str(), "--recover-prepare" | "--get-candidate") =>
        {
            let saved = client.operation_ref(&OperationKey::new(key)?);
            let candidate = client.harnesses().recover_prepare(&saved).await?;
            if action == "--get-candidate" {
                let candidate = candidate.ok_or("original preparation unavailable")?;
                serde_json::to_string(&candidate.get(&mut client).await?)?
            } else {
                serde_json::to_string(&candidate.map(|prepared| prepared.receipt))?
            }
        }
        (None, [action, key, base, skill, tools @ ..]) if action == "--prepare-skill" => {
            let request = DeriveHarnessRequest {
                from: HarnessRevisionRef::new(base)?,
                changes: HarnessChanges {
                    append_skill: Some(skill.clone()),
                    tools: (!tools.is_empty()).then(|| Some(tools.to_vec())),
                    ..Default::default()
                },
            };
            let candidate = client
                .harnesses()
                .prepare(&OperationKey::new(key)?, request)
                .await?;
            serde_json::to_string(&candidate.receipt)?
        }
        (None, [action, limit, after @ ..])
            if action == "--list-candidates" && after.len() <= 1 =>
        {
            let page = client
                .harnesses_list(ListHarnessesRequest {
                    scope_agent_ref: None,
                    after: after.first().cloned(),
                    limit: limit.parse()?,
                })
                .await?;
            serde_json::to_string(&page)?
        }
        (None, [action, before, after]) if action == "--diff-candidates" => {
            let request = DiffHarnessRequest {
                before: HarnessRevisionRef::new(before)?,
                after: HarnessRevisionRef::new(after)?,
            };
            serde_json::to_string(&client.harnesses_diff(request).await?)?
        }
        (None, [action, _, tail @ ..]) if action == "--observe-child" && tail.len() <= 2 => {
            let child = client
                .observed_child_agent()
                .ok_or("missing observed child Agent")?
                .clone();
            let request = snapshot_request(GetJobRequest::from(child), tail)?;
            serde_json::to_string(&client.jobs_get(request).await?)?
        }
        (None, [action, key]) if action == "--operation" => {
            let reference = client.operation_ref(&OperationKey::new(key)?);
            serde_json::to_string(&client.operation_receipt(&reference).await?)?
        }
        (None, [action, _, key, expected, revision]) if action == "--activate-child" => {
            let child = client
                .selected_harness_agent()
                .ok_or("missing selected child harness target")?
                .clone();
            let receipt = client
                .agent(&child)
                .use_harness(
                    HarnessRevisionRef::new(revision)?,
                    expected.parse::<u64>()?.into(),
                    OperationKey::new(key)?,
                )
                .await?;
            serde_json::to_string(&receipt)?
        }
        (None, [action, key]) if action == "--recover-create" => {
            let saved = client.operation_ref(&OperationKey::new(key)?);
            let creation = client.agents().recover_create(&saved).await?;
            serde_json::to_string(&creation.map(|created| created.receipt))?
        }
        (None, [action, args @ ..]) if matches!(action.as_str(), "--send" | "--send-child") => {
            let (target, key, text) = match (action.as_str(), args) {
                ("--send", [key, text]) => (origin, key, text),
                ("--send-child", [_, key, text]) => (
                    client
                        .selected_child_agent()
                        .ok_or("missing selected child")?
                        .clone(),
                    key,
                    text,
                ),
                _ => return Err(USAGE.into()),
            };
            let receipt = client
                .agent(&target)
                .send(text.as_str(), OperationKey::new(key)?)
                .await?;
            serde_json::to_string(&receipt)?
        }
        (None, [action, args @ ..])
            if matches!(action.as_str(), "--resume-child" | "--resume-run") =>
        {
            let (target, key) = match (action.as_str(), args) {
                ("--resume-run", [key]) => (origin, key),
                ("--resume-child", [key] | [_, key]) => {
                    let selected = client
                        .selected_child_turn()
                        .ok_or("missing selected child Turn")?;
                    (AgentRef::new(selected.agent_ref())?, key)
                }
                _ => return Err(USAGE.into()),
            };
            let operation = client.operation_ref(&OperationKey::new(key)?);
            let wait = RunWait {
                max_reads: if client.supports_turn_observation()
                    || client.selected_child_turn().is_some()
                {
                    2
                } else {
                    1
                },
                poll_interval_ms: 0,
            };
            let run = client.agent(&target).resume_run(&operation, wait).await?;
            serde_json::to_string(&run)?
        }
        (None, [action, args @ ..]) if history => {
            let (agent, page) = match (action.as_str(), args) {
                ("--turn-history", page) => {
                    if !client.supports_turn_timeline() {
                        return Err(
                            "owner does not export bound Agent Turn history on this attachment"
                                .into(),
                        );
                    }
                    (origin, page)
                }
                ("--child-history", [_, page @ ..]) => (
                    client
                        .selected_child_history_agent()
                        .ok_or("missing child history target")?
                        .clone(),
                    page,
                ),
                _ => return Err(USAGE.into()),
            };
            let (page, max_pages) = match page {
                [page @ .., flag, count] if flag == "--max-pages" => (page, count.parse()?),
                _ => (page, 1),
            };
            let (limit, cursor) = match page {
                [limit] => (limit, None),
                [limit, cursor] => (limit, Some(cursor.clone())),
                _ => return Err(USAGE.into()),
            };
            let mut request = ListTurnsRequest::new(agent, limit.parse()?);
            request.cursor = cursor;
            let mut pages = client.turn_history_pages(request, max_pages);
            while let Some(page) = pages.next().await? {
                let mut out = std::io::stdout().lock();
                serde_json::to_writer(&mut out, &page)?;
                writeln!(out)?;
                out.flush()?;
            }
            return Ok(());
        }
        _ if history => return Err(USAGE.into()),
        (turn, [action, args @ ..]) if matches!(action.as_str(), "--cancel" | "--cancel-child") => {
            let (turn, key) = match (turn, action.as_str(), args) {
                (Some(turn), "--cancel", [key]) => {
                    if !client.supports_turn_cancel() {
                        return Err(
                            "owner does not export Turn cancellation on this attachment".into()
                        );
                    }
                    (turn, key)
                }
                (None, "--cancel-child", [_, key] | [_, _, key]) => (
                    client
                        .selected_child_cancel_turn()
                        .ok_or("missing selected child cancellation target")?
                        .clone(),
                    key,
                ),
                _ => return Err(USAGE.into()),
            };
            let request = CancelJobRequest {
                target: turn.into(),
                expected_revision: None,
            };
            serde_json::to_string(&client.jobs_cancel(OperationKey::new(key)?, request).await?)?
        }
        (None, _) if !client.supports_agent_observation() => {
            return Err("owner does not export bound Agent observation on this attachment".into());
        }
        (None, [action]) if action == "--active-turn" => {
            let JobSnapshot::Snapshot {
                value: JobSnapshotValue::Agent { agent, .. },
                ..
            } = client.jobs_get(origin).await?
            else {
                return Err("expected an initial snapshot of the bound Agent".into());
            };
            serde_json::to_string(&agent.active_turn_ref()?)?
        }
        (turn, [action, key]) if action == "--receipt" => {
            let turn = turn.ok_or("receipt lookup requires the original Turn ref")?;
            let operation = client.operation_ref(&OperationKey::new(key)?);
            let receipt = client
                .operation_receipt(&operation)
                .await?
                .and_then(|r| r.value);
            let Some(OperationView::JobsCancel(receipt)) = receipt else {
                return Err(
                    "original cancellation receipt unavailable for this owner, origin and key"
                        .into(),
                );
            };
            if receipt.target.as_str() != turn.as_str() {
                return Err("original cancellation receipt belongs to a different target".into());
            }
            serde_json::to_string(&receipt)?
        }
        (turn, [] | [_] | [_, _]) => {
            let request = if let Some(turn) = turn {
                if !client.supports_turn_observation() {
                    return Err("owner does not export Turn observation on this attachment".into());
                }
                GetJobRequest::from(turn)
            } else {
                GetJobRequest::from(origin)
            };
            let request = snapshot_request(request, &options)?;
            serde_json::to_string(&client.jobs_get(request).await?)?
        }
        _ => return Err(USAGE.into()),
    };
    println!("{result}");
    Ok(())
}

#[cfg(target_os = "linux")]
fn snapshot_request(
    mut request: aw_client::contracts::GetJobRequest,
    options: &[String],
) -> Result<aw_client::contracts::GetJobRequest, Box<dyn std::error::Error>> {
    if let Some(after) = options.first() {
        request.after = Some(aw_client::contracts::JobVersion::new(after)?);
    }
    if let Some(wait) = options.get(1) {
        request.wait_ms = wait.parse()?;
    }
    Ok(request)
}

#[cfg(not(target_os = "linux"))]
fn main() -> Result<(), &'static str> {
    Err("attaching to the local owner socket requires Linux")
}
