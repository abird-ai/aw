//! Input schemas are derived from the same DTOs used by every control adapter.
//! Schemas describe JSON shape and portable bounds. Typed decoding and validation
//! remain authoritative for UTF-8 byte limits, u64 overflow and cross-field rules.

use super::*;
use crate::execution_ref::MAX_HANDLE_BYTES;
use schemars::{generate::SchemaSettings, JsonSchema, Schema, SchemaGenerator};
use serde_json::Value;
use std::{borrow::Cow, marker::PhantomData};

fn input_schema<T: JsonSchema>() -> Value {
    SchemaSettings::draft2020_12()
        .for_deserialize()
        .into_generator()
        .into_root_schema_for::<T>()
        .to_value()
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
            Self::JobsGet | Self::HarnessesForTurn => input_schema::<GetJobRequest>(),
            Self::JobsCancel => input_schema::<CancelTurnRequest>(),
            Self::OperationsGet => input_schema::<GetOperationRequest>(),
            Self::ObservationsRead => input_schema::<ReadObservationRequest>(),
            Self::ObservationsWatch => input_schema::<WatchObservationRequest>(),
            Self::InputsList => input_schema::<ListInputsRequest>(),
            Self::InputsRead => input_schema::<ReadInputRequest>(),
            Self::InputsAdd => input_schema::<AddInputsRequest>(),
            Self::InputsEdit => input_schema::<EditInputRequest>(),
            Self::InputsDelete => input_schema::<DeleteInputsRequest>(),
            Self::InputsSend => input_schema::<SendInputsRequest>(),
            Self::HarnessesPrepare => input_schema::<PrepareHarnessRequest>(),
            Self::HarnessesList => input_schema::<ListHarnessesRequest>(),
            Self::HarnessesGet => input_schema::<GetHarnessRequest>(),
            Self::HarnessesFork => input_schema::<ForkHarnessRequest>(),
            Self::HarnessesDiff => input_schema::<DiffHarnessRequest>(),
            Self::HarnessesBinding => input_schema::<GetHarnessBindingRequest>(),
            Self::HarnessesActivate => input_schema::<ActivateHarnessRequest>(),
        }
    }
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
fn scope_schema(prefixes: &[&str], suffix: &str) -> Schema {
    let handle = format!("[A-Za-z0-9][A-Za-z0-9._~-]{{0,{}}}", MAX_HANDLE_BYTES - 1);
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
string_schema!(
    ObservationCursor,
    identifier_schema(MAX_OBSERVATION_CURSOR_BYTES)
);
string_schema!(AgentRef, scope_schema(&["d:", "i:", "p:", "a:"], ""));
string_schema!(ProjectRef, scope_schema(&["d:", "i:", "p:"], ""));
string_schema!(PrincipalRef, scope_schema(&["d:", "i:"], ""));
string_schema!(SandboxRef, scope_schema(&["d:", "i:", "p:", "s:"], ""));
string_schema!(TurnRef, {
    let mut schema = scope_schema(&["d:", "i:", "p:", "a:"], "/t:[1-9][0-9]{0,19}");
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
