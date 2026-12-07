//! Flat tool parameters over the typed Control protocol. SDK calls keep their
//! native DTOs. MCP and in-process model tools share this argument projection.

use crate::{
    Call, ControlError, EffectState, ErrorCode, Method, OperationKey, Request, RequestId,
    ResultValue, MAX_REQUEST_BYTES,
};
use serde_json::{Map, Value};

/// Stable fallback for a model invocation. Original operation keys are scoped
/// by caller and Agent origin at the Store. An SDK or MCP caller provides its key.
pub fn invocation_key(method: Method, turn: u64, call_id: &str) -> OperationKey {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(b"aw.model.control.v1\0");
    // A journaled call keeps its original operation key across public spelling changes.
    let identity = match method {
        Method::Alarm => "clock.at",
        other => other.as_str(),
    };
    hash.update(identity.as_bytes());
    hash.update([0]);
    hash.update(turn.to_be_bytes());
    hash.update(call_id.as_bytes());
    OperationKey::new(format!("{:x}", hash.finalize())).expect("64 hexadecimal characters")
}

pub fn decode(
    id: RequestId,
    method: Method,
    mut arguments: Map<String, Value>,
) -> std::result::Result<Request, ControlError> {
    let invalid = || {
        control_error(
            ErrorCode::InvalidArgument,
            "Arguments do not match the closed AW tool contract.",
            EffectState::NotStarted,
        )
    };
    let operation_key = if method.requires_operation_key() {
        Some(
            serde_json::from_value::<OperationKey>(
                arguments.remove("operation_key").ok_or_else(invalid)?,
            )
            .map_err(|_| invalid())?,
        )
    } else {
        // operations.get owns its lookup key inside the original parameters.
        None
    };
    let raw = serde_json::value::to_raw_value(&arguments).map_err(|_| invalid())?;
    if raw.get().len() > MAX_REQUEST_BYTES {
        return Err(control_error(
            ErrorCode::LimitExceeded,
            "AW tool arguments exceed their byte limit.",
            EffectState::NotStarted,
        ));
    }
    let call = Call::decode_params(method, &raw).map_err(|_| invalid())?;
    let request = Request::new(id, call, operation_key).map_err(|_| invalid())?;
    if crate::bounded_json::encoded_size(&request, MAX_REQUEST_BYTES).is_err() {
        return Err(control_error(
            ErrorCode::LimitExceeded,
            "AW control request exceeds its byte limit.",
            EffectState::NotStarted,
        ));
    }
    Ok(request)
}

fn control_error(
    code: ErrorCode,
    message: &'static str,
    effect_state: EffectState,
) -> ControlError {
    ControlError {
        code,
        message: message.into(),
        effect_state,
    }
}

pub fn result_value(value: ResultValue) -> serde_json::Result<Value> {
    match value {
        ResultValue::FsWatch(value) | ResultValue::Alarm(value) => serde_json::to_value(value),
        ResultValue::EventsRead(value) => serde_json::to_value(value),
        ResultValue::EventsSubscribe(value) => serde_json::to_value(value),
        ResultValue::EventsPublish(value) => serde_json::to_value(value),
        ResultValue::SystemDescribe(value) => serde_json::to_value(value),
        ResultValue::AgentsGet(value)
        | ResultValue::AgentsCreate(value)
        | ResultValue::AgentsClose(value)
        | ResultValue::AgentsEdit(value)
        | ResultValue::AgentsAdmission(value)
        | ResultValue::AgentsAccessSet(value) => serde_json::to_value(value),
        ResultValue::AgentsList(value) => serde_json::to_value(value),
        ResultValue::SandboxesList(value) => serde_json::to_value(value),
        ResultValue::AgentsAccessList(value) => serde_json::to_value(value),
        ResultValue::AgentsSend(value) => serde_json::to_value(value),
        ResultValue::InputsList(value) => serde_json::to_value(value),
        ResultValue::InputsRead(value) => serde_json::to_value(value),
        ResultValue::InputsAdd(value)
        | ResultValue::InputsEdit(value)
        | ResultValue::InputsDelete(value)
        | ResultValue::InputsSend(value) => serde_json::to_value(value),
        ResultValue::HarnessesPrepare(value) => serde_json::to_value(value),
        ResultValue::HarnessesList(value) => serde_json::to_value(value),
        ResultValue::HarnessesGet(value) => serde_json::to_value(value),
        ResultValue::HarnessesDiff(value) => serde_json::to_value(value),
        ResultValue::HarnessesActivate(value) => serde_json::to_value(value),
        ResultValue::JobsList(value) => serde_json::to_value(value),
        ResultValue::JobsGet(value) => serde_json::to_value(value),
        ResultValue::JobsSend(value) => serde_json::to_value(value),
        ResultValue::JobsAck(value) => serde_json::to_value(value),
        ResultValue::JobsRead(value) => serde_json::to_value(value),
        ResultValue::JobsCancel(value) => serde_json::to_value(value),
        ResultValue::OperationsGet(value) => serde_json::to_value(value),
    }
}

/// Schema of the flat arguments (the operation key belongs to keyed mutations).
#[cfg(feature = "schema")]
pub fn schema(method: Method) -> Result<Map<String, Value>, crate::ValidationError> {
    flat_schema(method, method.params_schema())
}

/// Flat arguments supported by one bound endpoint.
#[cfg(feature = "schema")]
pub fn schema_for(
    method: Method,
    capabilities: &crate::Capabilities,
) -> Result<Map<String, Value>, crate::ValidationError> {
    flat_schema(method, method.params_schema_for(capabilities))
}

/// List published finite children and/or the Turn timeline of a selected Agent.
#[cfg(feature = "schema")]
pub fn selected_jobs_list_schema(
    finite: bool,
    history_agent: Option<&crate::AgentRef>,
) -> Result<Map<String, Value>, crate::ValidationError> {
    let agent =
        history_agent.map(|reference| serde_json::json!({"type":"string", "const":reference}));
    flat_schema(
        Method::JobsList,
        crate::wire::schema::list_schema(finite, agent),
    )
}

/// Success payloads advertised by a jobs.list exporter with these selected scopes.
#[cfg(feature = "schema")]
pub fn selected_jobs_list_result_schema(finite: bool, history: bool) -> Value {
    use crate::wire::schema::output_schema;
    match (finite, history) {
        (true, true) => Method::JobsList.result_schema(),
        (true, false) => output_schema::<crate::TurnChildren>(),
        (false, true) => output_schema::<crate::AgentTurns>(),
        (false, false) => Value::Bool(false),
    }
}

/// Flat jobs.get arguments for endpoints that can observe only finite roots.
#[cfg(feature = "schema")]
pub fn finite_get_schema() -> Result<Map<String, Value>, crate::ValidationError> {
    selected_jobs_schema(Method::JobsGet, true, None)
}

/// Flat jobs.cancel arguments for endpoints that can cancel only finite roots.
#[cfg(feature = "schema")]
pub fn finite_cancel_schema() -> Result<Map<String, Value>, crate::ValidationError> {
    selected_jobs_schema(Method::JobsCancel, true, None)
}

/// Flat jobs.get or jobs.cancel arguments for the published finite roots and/or
/// exact source Jobs selected by this connection.
#[cfg(feature = "schema")]
pub fn selected_jobs_schema<'a>(
    method: Method,
    finite_roots: bool,
    sources: impl IntoIterator<Item = &'a crate::SourceJobRef>,
) -> Result<Map<String, Value>, crate::ValidationError> {
    if !matches!(method, Method::JobsGet | Method::JobsCancel) {
        return Err(crate::ValidationError("expected jobs.get or jobs.cancel"));
    }
    selected_job_arguments(method, finite_roots, sources, None, None)
}

/// Flat jobs.get arguments for the selected Turn, source Jobs and published finite roots.
#[cfg(feature = "schema")]
pub fn selected_jobs_get_schema<'a>(
    finite_roots: bool,
    sources: impl IntoIterator<Item = &'a crate::SourceJobRef>,
    turn: Option<&'a crate::TurnRef>,
) -> Result<Map<String, Value>, crate::ValidationError> {
    selected_jobs_get_schema_with_agent(finite_roots, sources, turn, None)
}

/// Flat jobs.get arguments with an optional exact Agent in addition to the selected Jobs.
#[cfg(feature = "schema")]
pub fn selected_jobs_get_schema_with_agent<'a>(
    finite_roots: bool,
    sources: impl IntoIterator<Item = &'a crate::SourceJobRef>,
    turn: Option<&'a crate::TurnRef>,
    agent: Option<&'a crate::AgentRef>,
) -> Result<Map<String, Value>, crate::ValidationError> {
    selected_job_arguments(Method::JobsGet, finite_roots, sources, turn, agent)
}

/// Flat jobs.cancel arguments for the selected Turn, source Jobs and published finite roots.
#[cfg(feature = "schema")]
pub fn selected_jobs_cancel_schema<'a>(
    finite_roots: bool,
    sources: impl IntoIterator<Item = &'a crate::SourceJobRef>,
    turn: Option<&'a crate::TurnRef>,
) -> Result<Map<String, Value>, crate::ValidationError> {
    selected_job_arguments(Method::JobsCancel, finite_roots, sources, turn, None)
}

#[cfg(feature = "schema")]
fn selected_job_arguments<'a>(
    method: Method,
    finite_roots: bool,
    sources: impl IntoIterator<Item = &'a crate::SourceJobRef>,
    turn: Option<&'a crate::TurnRef>,
    agent: Option<&'a crate::AgentRef>,
) -> Result<Map<String, Value>, crate::ValidationError> {
    let exact = sources
        .into_iter()
        .map(crate::SourceJobRef::as_str)
        .chain(turn.map(crate::TurnRef::as_str))
        .chain(agent.map(crate::AgentRef::as_str));
    let mut schema = method.params_schema();
    schema["properties"]["ref"] = crate::wire::schema::selected_job_ref(finite_roots, exact);
    flat_schema(method, schema)
}

/// Flat agents.create arguments for a private child in the bound origin's Project.
#[cfg(feature = "schema")]
pub fn private_taskless_create_schema() -> Result<Map<String, Value>, crate::ValidationError> {
    private_create_schema(false)
}

/// Flat private creation arguments, optionally including the initial user task.
#[cfg(feature = "schema")]
pub fn private_create_schema(
    allow_task: bool,
) -> Result<Map<String, Value>, crate::ValidationError> {
    selected_private_create_schema(allow_task, false)
}

/// Private creation arguments with independently selected task and harness fields.
#[cfg(feature = "schema")]
pub fn selected_private_create_schema(
    allow_task: bool,
    allow_harness: bool,
) -> Result<Map<String, Value>, crate::ValidationError> {
    let method = Method::AgentsCreate;
    let mut params = method.params_schema();
    let mut schema = serde_json::json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "title": params["properties"]["title"].take(),
            "access": {"const": crate::AgentCreateAccess::Private},
            "sandbox": {"const": crate::AgentSandboxSelection::Auto}
        }
    });
    if allow_task {
        schema["properties"]["task"] = params["properties"]["task"].take();
    }
    if allow_harness {
        schema["properties"]["harness_revision"] = params["properties"]["harness_revision"].take();
    }
    flat_schema(method, schema)
}

/// Flat harnesses.list arguments for the bound Agent's private candidates.
#[cfg(feature = "schema")]
pub fn bound_harness_list_schema(
    origin: &crate::AgentRef,
) -> Result<Map<String, Value>, crate::ValidationError> {
    let method = Method::HarnessesList;
    let mut schema = method.params_schema();
    schema["properties"]["scope_agent_ref"] = serde_json::json!({"enum": [null, origin]});
    flat_schema(method, schema)
}

/// Flat agents.send arguments for the exact Agent selected by an attachment.
#[cfg(feature = "schema")]
pub fn bound_agent_send_schema(
    origin: &crate::AgentRef,
) -> Result<Map<String, Value>, crate::ValidationError> {
    bound_agent_write_schema(Method::AgentsSend, origin)
}

/// Flat write arguments restricted to one selected Agent.
#[cfg(feature = "schema")]
pub fn bound_agent_write_schema(
    method: Method,
    target: &crate::AgentRef,
) -> Result<Map<String, Value>, crate::ValidationError> {
    if !matches!(method, Method::AgentsSend | Method::HarnessesActivate) {
        return Err(crate::ValidationError("expected a selected Agent write"));
    }
    let mut schema = method.params_schema();
    schema["properties"]["agent_ref"]["const"] = Value::String(target.as_str().to_owned());
    flat_schema(method, schema)
}

/// Flat fs.watch arguments for a non-waking directory stream under the issuing Agent.
#[cfg(feature = "schema")]
pub fn directory_watch_schema(
    origin: &crate::AgentRef,
) -> Result<Map<String, Value>, crate::ValidationError> {
    let mut schema = crate::wire::schema::input_schema::<crate::sources::FileChanges>();
    schema["required"]
        .as_array_mut()
        .expect("file change fields")
        .push("turn".into());
    bound_source_schema(Method::FsWatch, schema, origin)
}

/// Flat alarm arguments for a non-waking alarm under the issuing Agent.
#[cfg(feature = "schema")]
pub fn alarm_schema(
    origin: &crate::AgentRef,
) -> Result<Map<String, Value>, crate::ValidationError> {
    bound_source_schema(Method::Alarm, Method::Alarm.params_schema(), origin)
}

/// Flat jobs.get or jobs.cancel arguments for exact Turns of the given Agent.
#[cfg(feature = "schema")]
pub fn bound_turn_jobs_schema(
    method: Method,
    origin: &crate::AgentRef,
) -> Result<Map<String, Value>, crate::ValidationError> {
    if !matches!(method, Method::JobsGet | Method::JobsCancel) {
        return Err(crate::ValidationError("expected jobs.get or jobs.cancel"));
    }
    let mut schema = method.params_schema();
    schema["properties"]["ref"] = bound_turn_ref_schema(origin);
    flat_schema(method, schema)
}

#[cfg(feature = "schema")]
fn bound_turn_ref_schema(origin: &crate::AgentRef) -> Value {
    // Canonical handles are ASCII. Period is their only regexp metacharacter.
    let agent = origin.as_str().replace('.', "[.]");
    let turn = format!("^{agent}{}$", crate::wire::schema::TURN_SUFFIX_PATTERN);
    serde_json::json!({"type":"string","pattern":turn})
}

#[cfg(feature = "schema")]
fn bound_source_schema(
    method: Method,
    mut schema: Value,
    origin: &crate::AgentRef,
) -> Result<Map<String, Value>, crate::ValidationError> {
    schema["properties"]["turn"] = bound_turn_ref_schema(origin);
    schema["properties"]["wake"] =
        serde_json::json!({"type":"boolean","const":false,"default":false});
    flat_schema(method, schema)
}

/// Flat events.read arguments restricted to one selected registration's exact subject.
#[cfg(feature = "schema")]
pub fn events_read_subject_schema(
    subject: &crate::events::EventSubject,
) -> Result<Map<String, Value>, crate::ValidationError> {
    let mut schema = Method::EventsRead.params_schema();
    schema["properties"]["subject"]["const"] = Value::String(subject.as_str().to_owned());
    flat_schema(Method::EventsRead, schema)
}

/// Flat events.subscribe arguments for one selected watch and its authorized recipient.
#[cfg(feature = "schema")]
pub fn events_subscribe_subject_schema(
    subject: &crate::events::EventSubject,
    recipient: &crate::AgentRef,
) -> Result<Map<String, Value>, crate::ValidationError> {
    let mut schema = Method::EventsSubscribe.params_schema();
    schema["properties"]["subject"]["const"] = Value::String(subject.as_str().to_owned());
    schema["properties"]["recipient_ref"]["const"] = Value::String(recipient.as_str().to_owned());
    flat_schema(Method::EventsSubscribe, schema)
}

/// Input schema for the jobs.read representations supported by the bound finite output owner.
#[cfg(feature = "schema")]
pub fn read_schema(
    for_ack: bool,
    binary: bool,
) -> Result<Map<String, Value>, crate::ValidationError> {
    flat_schema(
        Method::JobsRead,
        crate::wire::schema::stream_read_schema(for_ack, binary),
    )
}

#[cfg(feature = "schema")]
fn flat_schema(
    method: Method,
    mut schema: Value,
) -> Result<Map<String, Value>, crate::ValidationError> {
    let schema = schema.as_object_mut().ok_or(crate::ValidationError(
        "AW parameter schema must be an object",
    ))?;
    if method.requires_operation_key() {
        schema
            .entry("properties")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or(crate::ValidationError(
                "AW schema properties must be an object",
            ))?
            .insert("operation_key".into(), OperationKey::schema());
        schema
            .entry("required")
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or(crate::ValidationError(
                "AW required properties must be an array",
            ))?
            .push(Value::String("operation_key".into()));
    }
    Ok(std::mem::take(schema))
}

pub fn description(method: Method) -> &'static str {
    match method {
        Method::Alarm => "Register one alarm under the issuing Turn. at is UTC Unix milliseconds as a decimal string. Returns the original Job ref.",
        Method::FsWatch => "Watch a scoped path. Use until for a one-shot file condition or on for directory changes. Returns a Job ref; continuous watches also return a replay checkpoint.",
        Method::EventsRead => "Read authorized Event facts from a reusable checkpoint. Start with now or earliest, then pass the returned next checkpoint. Save it after processing the page.",
        Method::EventsSubscribe => "Set future delivery of matching Events to the exact authorized Agent. Keep the original operation key for recovery.",
        Method::EventsPublish => "Publish a custom marker as an authorized open Agent. Keep the original operation key for recovery.",
        Method::SystemDescribe => "Describe the bound AW origin, control capabilities and limits.",
        Method::AgentsGet => "Read current Agent state with current authorization.",
        Method::AgentsList => "List a bounded page of currently visible Agents in a Project.",
        Method::SandboxesList => "List logical Sandbox metadata in the bound Project. Use next_cursor for the next page; request a smaller limit if the complete result exceeds the MCP byte limit.",
        Method::AgentsCreate => "Create and activate an Agent through the configured host. Keep operation_key for this exact intent; inspect operations.get after uncertainty.",
        Method::AgentsClose => "Close an Agent using expected_revision through its original lifecycle owner. Closing may precede terminal settlement; inspect current state after response loss. MCP cancellation does not cancel an entered close.",
        Method::AgentsEdit => "Set an Agent title using expected_revision. Inspect current state after an uncertain reply.",
        Method::AgentsAdmission => "Open or hold Agent admission using expected_revision; this does not cancel an active Turn.",
        Method::AgentsAccessList => "Read the Agent owner, explicit access grants and current permissions.",
        Method::AgentsAccessSet => "Set an Agent access grant using expected_revision. Explicit permissions:null revokes the grant.",
        Method::AgentsSend => "Commit input through the original Agent Queue. Keep operation_key for this exact intent; acceptance is not Turn completion.",
        Method::InputsList => "Read the complete bounded order and intent of staged inputs without loading their text.",
        Method::InputsRead => "Read a bounded UTF-8 text chunk from one staged input at an exact plan revision. Offsets and limits count bytes.",
        Method::InputsAdd => "Add staged input drafts using expected_revision and operation_key. Keep the key and exact arguments after response loss.",
        Method::InputsEdit => "Edit or reorder one staged input using expected_revision and operation_key. Keep the key and exact arguments after response loss.",
        Method::InputsDelete => "Delete selected staged input drafts using expected_revision and operation_key. Keep the key and exact arguments after response loss.",
        Method::InputsSend => "Commit staged inputs through their original Queue or Control owners using expected_revision and operation_key. Acceptance is not Turn completion.",
        Method::HarnessesPrepare => "Persist a private immutable harness candidate. Keep operation_key and inspect operations.get after uncertainty. This does not resolve executable code or activate an Agent.",
        Method::HarnessesList => "List the caller's private harness revisions and digests for one Agent (default: the bound origin), including inactive candidates. Continue with next_after; use harnesses.get for a definition.",
        Method::HarnessesGet => "Read an authorized exact harness candidate and its normalized definition.",
        Method::HarnessesDiff => "Compare two authorized exact harness candidates by semantic fields, settings and component dependencies.",
        Method::HarnessesActivate => "Activate a compatible prepared candidate through this host's original native Agent owner before the next Turn. Requires idle original execution, the current expected_binding and a stable operation_key. After uncertainty inspect operations.get; do not choose a new key or infer that old work changed.",
        Method::JobsList => "List direct finite Jobs under a Turn, or use scope=turns on a selected Agent for its Turn history. Pass next_cursor as cursor until it is null.",
        Method::JobsSend => "Write exact text or EOF to an open Process stdin or an interactive Graph node. Save the operation key and recover an uncertain outcome with operations.get.",
        Method::JobsAck => "Acknowledge a contiguous prefix delivered to this consumer, or explicitly finish its enrolled streams on a terminal node. Save the operation key for recovery.",
        Method::JobsRead => "Read an absolute byte range from a Process ref or Graph node ref (append /n:1 through /n:total to the Graph ref). UTF-8 text is the default. Where advertised, select base64 for arbitrary bytes. Use result for any node, stdout or stderr for shell output. Supply an absolute byte offset as a decimal string and a limit of 1 to 16384 bytes. At a null next_offset, check writer_finished to distinguish the current retained end from completion.",
        Method::JobsGet => "Read current status for a canonical ref supported by this endpoint. Supply the previous version to compare, optionally waiting up to 30000 ms.",
        Method::JobsCancel => "Request cancellation through the original owner. Keep operation_key; applied delivery is not settled completion.",
        Method::OperationsGet => "Recover the recorded outcome of a previous write using its operation_key, including any resource ref the write produced.",
    }
}
