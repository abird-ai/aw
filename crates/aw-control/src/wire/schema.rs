//! Wire schemas are derived from the same DTOs used by every control adapter.
//! Schemas describe JSON shape and portable bounds. Typed decoding and validation
//! remain authoritative for UTF-8 byte limits, u64 overflow and cross-field rules.

use super::*;
use crate::execution_ref::MAX_HANDLE_BYTES;
use schemars::{generate::SchemaSettings, JsonSchema, Schema, SchemaGenerator};
use serde_json::Value;
use std::{borrow::Cow, marker::PhantomData};

pub(crate) fn input_schema<T: JsonSchema>() -> Value {
    SchemaSettings::draft2020_12()
        .for_deserialize()
        .into_generator()
        .into_root_schema_for::<T>()
        .to_value()
}

pub(crate) fn output_schema<T: JsonSchema>() -> Value {
    SchemaSettings::draft2020_12()
        .for_serialize()
        .into_generator()
        .into_root_schema_for::<T>()
        .to_value()
}

impl JsonSchema for HarnessSpec {
    fn schema_name() -> Cow<'static, str> {
        "HarnessSpec".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        schemars::json_schema!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "definition": generator.subschema_for::<HarnessDefinition>(),
                "from": generator.subschema_for::<HarnessRevisionRef>(),
                "changes": {"allOf": [generator.subschema_for::<HarnessChanges>()], "minProperties": 1}
            },
            "oneOf": [{"required": ["definition"]}, {"required": ["from", "changes"]}],
            "dependentRequired": {"from": ["changes"], "changes": ["from"]}
        })
    }
}

// Keep the top-level object flat so an adapter can add its operation key
// and bind the issuing Turn without rewriting either source alternative.
impl JsonSchema for WatchFileRequest {
    fn schema_name() -> Cow<'static, str> {
        "WatchFileRequest".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        use crate::sources::{FileChangeKind, FileCondition};
        schemars::json_schema!({
            "type": "object",
            "additionalProperties": false,
            "required": ["turn", "path"],
            "properties": {
                "turn": generator.subschema_for::<TurnRef>(),
                "path": {"type":"string","minLength":1,"maxLength":4096},
                "until": generator.subschema_for::<FileCondition>(),
                "on": {"type":"array","items":generator.subschema_for::<FileChangeKind>(),"minItems":1,"maxItems":4,"uniqueItems":true},
                "recursive": {"type":"boolean","default":false},
                "wake": {"type":"boolean","default":false}
            },
            "oneOf": [{"required":["until"]}, {"required":["on"]}],
            "dependentRequired": {"recursive":["on"]}
        })
    }
}

// Project the declared Process variant into a flat tool object. Keep its generated
// field constraints and definitions, including the tagged text/EOF alternatives.
fn process_send_schema() -> Value {
    let mut schema = input_schema::<SendJobRequest>();
    let root = schema.as_object_mut().expect("send request schema");
    let variants = root.remove("oneOf").expect("tagged send variants");
    let process = variants
        .as_array()
        .and_then(|variants| {
            variants
                .iter()
                .find(|v| v["properties"]["mode"]["const"] == "process")
        })
        .and_then(Value::as_object)
        .expect("declared Process input variant");
    root.extend(process.clone());
    schema
}

pub(crate) fn selected_job_ref<'a>(
    finite_roots: bool,
    exact: impl IntoIterator<Item = &'a str>,
) -> Value {
    let mut choices = Vec::new();
    if finite_roots {
        choices.push(finite_ref_schema("").to_value());
    }
    choices.extend(
        exact
            .into_iter()
            .map(|reference| serde_json::json!({"type":"string","const":reference})),
    );
    match choices.len() {
        0 => Value::Bool(false),
        1 => choices.remove(0),
        _ => serde_json::json!({"anyOf":choices}),
    }
}

/// Method-level discovery predates Agent timelines. A selecting adapter supplies the
/// one Agent it may list. The catalog can describe the complete canonical contract.
pub(crate) fn list_schema(children: bool, agent: Option<Value>) -> Value {
    let Some(agent) = agent else {
        let mut schema = input_schema::<ListChildrenRequest>();
        if !children {
            schema["properties"]["ref"] = Value::Bool(false);
        }
        return schema;
    };
    let mut schema = input_schema::<ListTurnsRequest>();
    if children {
        let turn = TurnRef::json_schema(&mut SchemaGenerator::default()).to_value();
        schema["required"]
            .as_array_mut()
            .expect("required page fields")
            .retain(|field| field != "scope");
        schema["properties"]["ref"] = serde_json::json!({"anyOf":[turn, agent]});
        schema["if"] = serde_json::json!({"required":["scope"]});
        schema["then"] = serde_json::json!({"properties":{"ref":agent}});
        schema["else"] = serde_json::json!({"properties":{"ref":turn}});
    } else {
        schema["properties"]["ref"] = agent;
    }
    schema
}

pub(crate) fn stream_read_schema(for_ack: bool, binary: bool) -> Value {
    let mut schema = input_schema::<ReadStreamRequest>();
    if binary {
        schema["properties"]["encoding"] = serde_json::json!({
            "const":"base64", "description":"Return the selected raw bytes as a standard padded Base64 string. Omit for exact UTF-8 text."
        });
    }
    if for_ack {
        schema["properties"]["for_ack"] = serde_json::json!({
            "const":true, "description":"Credit this exact node page to the authenticated consumer for jobs.ack. Omit for inspection."
        });
        schema["if"] = serde_json::json!({"required":["for_ack"]});
        schema["then"] = serde_json::json!({"properties":{"ref": finite_node_ref(&mut SchemaGenerator::default())}});
    }
    schema
}

// Both profiles have the same metadata. Keep it at the root for tool consumers.
fn stream_result_schema() -> Value {
    let mut schema = output_schema::<StreamPage>();
    schema["title"] = "StreamReadPage".into();
    schema["description"] = "A retained finite stream page. All offsets and limits count raw bytes in either representation.".into();
    schema["required"]
        .as_array_mut()
        .expect("stream page fields")
        .retain(|field| field != "text");
    let mut binary = output_schema::<BinaryStreamPage>();
    schema["properties"]["base64"] = binary["properties"]["base64"].take();
    schema["oneOf"] = serde_json::json!([{"required":["text"]}, {"required":["base64"]}]);
    schema
}

impl Method {
    /// JSON Schema 2020-12 for this method's original parameters.
    ///
    /// This excludes transport envelopes and mutation operation keys. In
    /// particular, `operations.get` owns its lookup key as a parameter.
    /// Schemas are descriptive; [`Call::decode_params`] and [`Request::new`]
    /// enforce checked values and cross-field rules before dispatch.
    pub fn params_schema(self) -> Value {
        match self {
            Self::Alarm => input_schema::<AlarmRequest>(),
            Self::FsWatch => input_schema::<WatchFileRequest>(),
            Self::EventsRead => input_schema::<ReadEventsRequest>(),
            Self::EventsSubscribe => input_schema::<SubscribeEventsRequest>(),
            Self::EventsPublish => input_schema::<PublishEventRequest>(),
            Self::SystemDescribe => input_schema::<DescribeRequest>(),
            Self::SandboxesList => input_schema::<ListSandboxesRequest>(),
            Self::AgentsGet => input_schema::<GetAgentRequest>(),
            Self::AgentsList => input_schema::<ListAgentsRequest>(),
            Self::AgentsCreate => input_schema::<CreateAgentRequest>(),
            Self::AgentsEdit => input_schema::<EditAgentRequest>(),
            Self::AgentsAdmission => input_schema::<SetAgentAdmissionRequest>(),
            Self::AgentsClose => input_schema::<CloseAgentRequest>(),
            Self::AgentsAccessList => input_schema::<ListAgentAccessRequest>(),
            Self::AgentsAccessSet => input_schema::<SetAgentAccessRequest>(),
            Self::AgentsSend => input_schema::<SendTextRequest>(),
            Self::JobsList => list_schema(
                true,
                Some(AgentRef::json_schema(&mut SchemaGenerator::default()).to_value()),
            ),
            Self::JobsGet => input_schema::<GetJobRequest>(),
            Self::JobsSend => process_send_schema(),
            Self::JobsRead => stream_read_schema(true, true),
            Self::JobsAck => input_schema::<AckNodeRequest>(),
            Self::JobsCancel => input_schema::<CancelJobRequest>(),
            Self::OperationsGet => input_schema::<GetOperationRequest>(),
            Self::InputsList => input_schema::<ListInputsRequest>(),
            Self::InputsRead => input_schema::<ReadInputRequest>(),
            Self::InputsAdd => input_schema::<AddInputsRequest>(),
            Self::InputsEdit => input_schema::<EditInputRequest>(),
            Self::InputsDelete => input_schema::<DeleteInputsRequest>(),
            Self::InputsSend => input_schema::<SendInputsRequest>(),
            Self::HarnessesPrepare => input_schema::<HarnessSpec>(),
            Self::HarnessesList => input_schema::<ListHarnessesRequest>(),
            Self::HarnessesGet => input_schema::<GetHarnessRequest>(),
            Self::HarnessesDiff => input_schema::<DiffHarnessRequest>(),
            Self::HarnessesActivate => input_schema::<ActivateHarnessRequest>(),
        }
    }

    /// Input schema supported by method-level discovery. A bound exporter with
    /// the original finite cancellation capability can offer the full cancel schema.
    pub fn params_schema_for(self, capabilities: &Capabilities) -> Value {
        if self == Self::JobsList {
            return list_schema(true, None);
        }
        if self == Self::JobsRead {
            return stream_read_schema(capabilities.supports(Self::JobsAck), false);
        }
        let mut schema = self.params_schema();
        // Method discovery alone cannot attest a bound finite cancellation grant.
        if self == Self::JobsCancel
            || self == Self::JobsGet && !capabilities.supports(Self::JobsList)
        {
            schema["properties"]["ref"]["not"] =
                finite_root_ref(&mut SchemaGenerator::default()).to_value();
        }
        schema
    }

    /// JSON Schema 2020-12 for the serialized success payload (`result.value`),
    /// not the method tag, response envelope, error, or capability advertisement.
    /// Character limits do not measure UTF-8 bytes; decimal strings still need
    /// checked u64 parsing. [`ResultValue::validate`] checks queue state vs Turn
    /// allocation, retained operation tag vs receipt, byte offsets, page order
    /// and harness normalization/digests, among other semantic constraints.
    /// [`Response::validate_for`] additionally checks the original request (e.g.
    /// target, selection, revision and continuation/observation cursors).
    pub fn result_schema(self) -> Value {
        match self {
            Self::Alarm => source_registration_schema(SourceJobKind::Alarm),
            Self::FsWatch => source_registration_schema(SourceJobKind::File),
            Self::EventsRead => output_schema::<EventReadResult>(),
            Self::EventsSubscribe => applied_event_schema::<SubscriptionUpdate>(),
            Self::EventsPublish => applied_event_schema::<EventPublication>(),
            Self::SystemDescribe => output_schema::<SystemDescription>(),
            Self::SandboxesList => output_schema::<SandboxPage>(),
            Self::AgentsGet
            | Self::AgentsCreate
            | Self::AgentsEdit
            | Self::AgentsAdmission
            | Self::AgentsAccessSet => output_schema::<AgentView>(),
            Self::AgentsClose => {
                let mut schema = output_schema::<AgentView>();
                schema["properties"]["lifecycle"]["enum"] =
                    serde_json::json!([AgentLifecycle::Closing, AgentLifecycle::Closed]);
                schema
            }
            Self::AgentsList => output_schema::<AgentPage>(),
            Self::AgentsAccessList => output_schema::<AgentAccessView>(),
            Self::AgentsSend => output_schema::<InputSubmission>(),
            Self::JobsList => {
                let mut schema = output_schema::<JobListPage>();
                schema["type"] = "object".into();
                schema
            }
            Self::JobsGet => output_schema::<JobSnapshot>(),
            Self::JobsSend => {
                let mut schema = output_schema::<OperationReceipt<SendReceipt>>();
                schema["allOf"] = serde_json::json!([process_receipt_constraints()]);
                schema
            }
            Self::JobsRead => stream_result_schema(),
            Self::JobsAck => {
                let mut schema = output_schema::<OperationReceipt<AckReceipt>>();
                schema["allOf"] =
                    serde_json::json!([finite_receipt_constraints(serde_json::json!({}))]);
                schema
            }
            Self::JobsCancel => output_schema::<CancelReceipt>(),
            Self::OperationsGet => output_schema::<OperationLookup>(),
            Self::InputsList => output_schema::<InputPlanView>(),
            Self::InputsRead => output_schema::<InputText>(),
            Self::InputsAdd => applied_input_schema(InputOperation::Add),
            Self::InputsEdit => applied_input_schema(InputOperation::Edit),
            Self::InputsDelete => applied_input_schema(InputOperation::Delete),
            Self::InputsSend => applied_input_schema(InputOperation::Send),
            Self::HarnessesPrepare => output_schema::<HarnessPrepareReceipt>(),
            Self::HarnessesList => output_schema::<HarnessPage>(),
            Self::HarnessesGet => output_schema::<HarnessRevision>(),
            Self::HarnessesDiff => output_schema::<DiffHarnessResult>(),
            Self::HarnessesActivate => output_schema::<HarnessActivationReceipt>(),
        }
    }
}

// The retained receipt in operations.get has the same finite outcome as the direct response.
fn process_receipt_constraints() -> Value {
    finite_receipt_constraints(serde_json::json!({"properties":{"kind":{"const":"process_input"}}}))
}

fn finite_receipt_constraints(applied: Value) -> Value {
    serde_json::json!({
        "properties":{"execution_ref":false,"observation":false},
        "oneOf":[
            {"properties":{"disposition":{"const":"applied"},"value":applied}, "required":["value"]},
            {"properties":{"disposition":{"enum":["failed","unknown"]},"value":false}}
        ]
    })
}

pub(super) fn retained_process_receipt(generator: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({"allOf": [
        generator.subschema_for::<OperationReceipt<SendReceipt>>(), process_receipt_constraints()
    ]})
}

pub(super) fn retained_ack_receipt(generator: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({"allOf": [
        generator.subschema_for::<OperationReceipt<AckReceipt>>(), finite_receipt_constraints(serde_json::json!({}))
    ]})
}

fn source_registration_schema(kind: SourceJobKind) -> Value {
    let mut schema = output_schema::<SourceJobRegistration>();
    schema["properties"]["condition"]["properties"] = match kind {
        SourceJobKind::Alarm => serde_json::json!({"kind":{"const":"alarm"}}),
        SourceJobKind::File => serde_json::json!({"kind":{"enum":["file","changes"]}}),
    };
    schema
}

fn applied_event_schema<T: JsonSchema>() -> Value {
    let mut schema = output_schema::<OperationReceipt<T>>();
    schema["properties"]["disposition"] = serde_json::json!({"const":"applied"});
    let properties = schema["properties"].as_object_mut().unwrap();
    properties.remove("execution_ref");
    properties.remove("observation");
    schema["required"]
        .as_array_mut()
        .unwrap()
        .push("value".into());
    schema
}

// Only direct write successes require applied custody. The same Serde DTO
// inside operations.get also represents prepared, rejected and unknown receipts.
fn applied_input_schema(operation: InputOperation) -> Value {
    let mut schema = output_schema::<InputMutationReceipt>();
    let props = &mut schema["properties"];
    props["operation"]["const"] = serde_json::json!(operation);
    props["state"]["const"] = serde_json::json!(InputMutationState::Applied);
    props["resulting_revision"]["type"] = "string".into();
    if operation == InputOperation::Edit {
        props["input_ids"]["maxItems"] = 1.into();
    }
    schema
}

// Map cardinality uses maxProperties; a string/sequence length annotation
// cannot describe this object bound.
pub(super) fn harness_settings_schema(generator: &mut SchemaGenerator) -> Schema {
    let mut schema = <std::collections::BTreeMap<String, HarnessSetting>>::json_schema(generator);
    schema.insert("maxProperties".into(), Value::from(MAX_HARNESS_SETTINGS));
    schema.insert("propertyNames".into(), identifier_schema(64).to_value());
    schema
}

// Optional on the wire, but a present selection is always an array, never null.
pub(super) fn harness_hooks_schema(generator: &mut SchemaGenerator) -> Schema {
    let mut schema = <Vec<ComponentRef>>::json_schema(generator);
    schema.insert("maxItems".into(), Value::from(MAX_HARNESS_HOOKS));
    schema
}

pub(super) fn harness_tools_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({
        "type": "array",
        "maxItems": MAX_HARNESS_TOOLS,
        "uniqueItems": true,
        "items": {
            "type": "string", "minLength": 1,
            "maxLength": aw_agent_kernel::capability::MAX_NAME_BYTES,
            "pattern": "^[A-Za-z0-9_.-]+$"
        }
    })
}

pub(super) fn harness_tools_edit_schema(generator: &mut SchemaGenerator) -> Schema {
    let mut schema = harness_tools_schema(generator);
    schema.insert("type".into(), serde_json::json!(["array", "null"]));
    schema
}

impl HarnessDefinition {
    /// Bounded portable authoring shape; normalization checks graph semantics.
    pub fn schema() -> Value {
        input_schema::<Self>()
    }
}

impl OperationKey {
    /// Standalone JSON Schema for the shared stable operation identity.
    pub fn schema() -> Value {
        input_schema::<Self>()
    }
}

// Only custom wire representations need manual schemas. DTO shape, field names,
// defaults and closed-object rules are taken from their existing serde derives.
macro_rules! string_schema {
    ($name:ident, $schema:expr) => {
        impl JsonSchema for $name {
            fn inline_schema() -> bool {
                true
            }
            fn schema_name() -> Cow<'static, str> {
                stringify!($name).into()
            }
            fn schema_id() -> Cow<'static, str> {
                concat!("aw_control::wire::", stringify!($name)).into()
            }
            fn json_schema(_: &mut SchemaGenerator) -> Schema {
                $schema
            }
        }
    };
}

// Original owner-issued receipt IDs, not the shorter transport RequestId.
pub(super) fn receipt_id_schema(_: &mut SchemaGenerator) -> Schema {
    identifier_schema(128)
}

pub(super) const POSITIVE_DECIMAL: &str = "^[1-9][0-9]{0,19}$";

// Serde accepts explicit null on input but omits an unallocated Turn on output.
pub(super) fn optional_turn_schema(generator: &mut SchemaGenerator) -> Schema {
    let mut schema = if generator.contract().is_serialize() {
        DecimalU64::json_schema(generator)
    } else {
        Option::<DecimalU64>::json_schema(generator)
    };
    schema.insert("pattern".into(), POSITIVE_DECIMAL.into());
    schema
}

fn identifier_schema(max: usize) -> Schema {
    schemars::json_schema!({
        "type": "string",
        "minLength": 1,
        "maxLength": max,
        "pattern": "^[A-Za-z0-9._:-]+$"
    })
}

// Handles use the same ASCII alphabet and 64-byte bound as the pure ref parser.
// Keep the schema independent of host resolution and authority.
fn handle_pattern() -> String {
    format!("[A-Za-z0-9][A-Za-z0-9._~-]{{0,{}}}", MAX_HANDLE_BYTES - 1)
}

fn scope_schema(prefixes: &[&str], suffix: &str) -> Schema {
    let handle = handle_pattern();
    let mut pattern = String::from("^");
    for prefix in prefixes {
        pattern.push('/');
        pattern.push_str(prefix);
        pattern.push_str(&handle);
    }
    pattern.push_str(suffix);
    pattern.push('$');
    schemars::json_schema!({"type": "string", "pattern": pattern})
}

string_schema!(RequestId, identifier_schema(64));
string_schema!(HarnessRevisionRef, identifier_schema(128));
string_schema!(InputId, identifier_schema(MAX_INPUT_ID_BYTES));
string_schema!(OperationKey, identifier_schema(MAX_OPERATION_KEY_BYTES));
string_schema!(JobVersion, identifier_schema(MAX_JOB_VERSION_BYTES));
string_schema!(AgentRef, scope_schema(&["d:", "i:", "p:", "a:"], ""));
string_schema!(ProjectRef, scope_schema(&["d:", "i:", "p:"], ""));
string_schema!(PrincipalRef, scope_schema(&["d:", "i:"], ""));
string_schema!(SandboxRef, scope_schema(&["d:", "i:", "p:", "s:"], ""));
string_schema!(
    SourceJobRef,
    scope_schema(
        &["d:", "i:", "p:", "a:"],
        "/t:[1-9][0-9]{0,19}/j:src_[0-9a-f]{32}"
    )
);
fn finite_ref_schema(node_suffix: &str) -> Schema {
    let suffix = format!("/t:[1-9][0-9]{{0,19}}/j:{}{node_suffix}", handle_pattern());
    let mut schema = scope_schema(&["d:", "i:", "p:", "a:"], &suffix);
    schema.insert(
        "not".into(),
        serde_json::json!({"pattern": "/j:src_[0-9a-f]{32}(/|$)"}),
    );
    schema
}

string_schema!(FiniteRef, finite_ref_schema("(/n:[1-9][0-9]{0,9})?"));

pub(crate) fn finite_node_ref(_: &mut SchemaGenerator) -> Schema {
    finite_ref_schema("/n:[1-9][0-9]{0,9}")
}

pub(super) fn finite_root_ref(_: &mut SchemaGenerator) -> Schema {
    finite_ref_schema("")
}

pub(crate) const TURN_SUFFIX_PATTERN: &str = "/t:[1-9][0-9]{0,19}";

string_schema!(TurnRef, {
    let mut schema = scope_schema(&["d:", "i:", "p:", "a:"], TURN_SUFFIX_PATTERN);
    schema.insert(
        "description".into(),
        Value::String("Canonical Agent ref followed by a positive decimal u64 Turn ID.".into()),
    );
    schema
});
string_schema!(
    DecimalU64,
    schemars::json_schema!({
        "type": "string",
        "pattern": "^(0|[1-9][0-9]{0,19})$",
        "maxLength": 20,
        "description": "Canonical decimal u64 string, from 0 through 18446744073709551615. Revisions must be positive."
    })
);

/// Schema-only wrapper: the field is required while its value accepts null.
/// Using `schemars(required)` on Option would instead remove the null branch.
pub(super) struct RequiredNullable<T>(PhantomData<T>);

impl<T: JsonSchema> JsonSchema for RequiredNullable<T> {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> Cow<'static, str> {
        format!("RequiredNullable_{}", T::schema_name()).into()
    }
    fn schema_id() -> Cow<'static, str> {
        format!("aw_control::wire::RequiredNullable<{}>", T::schema_id()).into()
    }
    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        Option::<T>::json_schema(generator)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_schema_uses_live_portable_ceilings() {
        let description = Method::SystemDescribe.result_schema();
        assert_eq!(description["properties"]["api_version"]["const"], VERSION);
        let limits = &description["$defs"]["Limits"]["properties"];
        for (field, max) in [
            ("request_bytes", MAX_REQUEST_BYTES),
            ("response_bytes", MAX_RESPONSE_BYTES),
            ("text_bytes", MAX_TEXT_BYTES),
            ("operation_key_bytes", MAX_OPERATION_KEY_BYTES),
        ] {
            assert_eq!(limits[field]["minimum"], 1);
            assert_eq!(limits[field]["maximum"], max);
        }
        for (method, field, max) in [
            (Method::AgentsList, "agents", MAX_AGENT_LIST),
            (Method::AgentsAccessList, "entries", MAX_AGENT_ACCESS),
            (
                Method::SandboxesList,
                "items",
                usize::from(MAX_SANDBOX_LIST),
            ),
            (Method::InputsList, "items", MAX_INPUT_ITEMS),
            (
                Method::HarnessesList,
                "candidates",
                usize::from(MAX_HARNESS_LIST),
            ),
        ] {
            assert_eq!(method.result_schema()["properties"][field]["maxItems"], max);
        }
    }
}
