//! ABI-3 child → host calls. A port identifies a *requested* operation, not a grant.
//! The host resolves all keys/handles in the live invocation and checks the original
//! owner's schema, disclosure policy, authority and budget before returning any data.

use super::{Body, DefinitionRef, Role, Token};
use crate::{DecimalU64, ValidationError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

const MAX_TOOLS: usize = 32;
/// Maximum typed Event rows in one ABI 3 read.
pub const MAX_EVENTS: usize = 256;
/// Maximum choices in a scoped model projection or UI selection.
pub const MAX_CHOICES: usize = 32;
const MAX_UI_TEXT: usize = 4096;
const MAX_SETTING_TEXT: usize = 2048;
const MAX_SAFE_INTEGER: i64 = (1_i64 << 53) - 1;
const MIN_SAFE_INTEGER: i64 = -MAX_SAFE_INTEGER;

/// Distinct host-selectable ports. Inspection never implies call, selection or mutation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Port {
    ToolsInspect,
    ToolsCall,
    ToolsSetVisible,
    StateRead,
    StateAppend,
    EventsRead,
    EventsPublish,
    SettingsGet,
    ModelsRead,
    ModelsSelect,
    ProcessLaunch,
    ProcessControl,
    Ui,
}

impl Port {
    /// Read-only does not imply permission to disclose the result. UI is interactive.
    pub const fn is_read_only(self) -> bool {
        match self {
            Self::ToolsInspect
            | Self::StateRead
            | Self::EventsRead
            | Self::SettingsGet
            | Self::ModelsRead => true,
            Self::ToolsCall
            | Self::ToolsSetVisible
            | Self::StateAppend
            | Self::EventsPublish
            | Self::ModelsSelect
            | Self::ProcessLaunch
            | Self::ProcessControl
            | Self::Ui => false,
        }
    }
}

/// Requesting stop does not claim that the original process owner proved termination.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ProcessAction {
    Stop,
}

// Keep every method, its required scope member and its port classification together.
macro_rules! calls {
    ($($variant:ident($method:literal, $port:ident) {
        $($(#[$attr:meta])* $field:ident: $ty:ty),* $(,)?
    }),* $(,)?) => {
        #[derive(Clone, Debug, Serialize, Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(tag = "method", content = "params", deny_unknown_fields)]
        pub enum PortCall {
            $(#[serde(rename = $method)]
            $variant { invocation: Token, $($(#[$attr])* $field: $ty,)* },)*
        }

        impl PortCall {
            pub fn invocation(&self) -> &Token {
                match self { $(Self::$variant { invocation, .. } => invocation,)* }
            }

            pub fn port(&self) -> Port {
                match self { $(Self::$variant { .. } => Port::$port,)* }
            }
        }
    };
}

calls! {
    ToolsRegistered("ctx.tools.registered", ToolsInspect) {},
    ToolsCallable("ctx.tools.callable", ToolsInspect) {},
    ToolsVisible("ctx.tools.visible", ToolsInspect) {},
    ToolsCall("ctx.tools.call", ToolsCall) { tool: DefinitionRef, arguments: Body },
    ToolsSetVisible("ctx.tools.set_visible", ToolsSetVisible) {
        #[cfg_attr(feature = "schema", schemars(length(max = MAX_TOOLS)))]
        tools: Vec<DefinitionRef>,
    },
    StateGet("ctx.state.get", StateRead) { key: Token },
    StateAppend("ctx.state.append", StateAppend) {
        key: Token, value: Body,
        /// Replacement values always compare against an observed per-key revision.
        expected_seq: DecimalU64,
    },
    // `event` identifies one registered typed stream, not a caller-supplied subject or actor.
    EventsRead("ctx.events.read", EventsRead) {
        event: DefinitionRef, after: Token,
        #[cfg_attr(feature = "schema", schemars(range(min = 1, max = MAX_EVENTS)))]
        limit: u16,
    },
    EventsPublish("ctx.events.publish", EventsPublish) {
        event: DefinitionRef,
        /// Registered payload: object, at most 4096 compact JSON bytes and depth 8.
        data: Body,
    },
    SettingsGet("ctx.settings.get", SettingsGet) { key: Token },
    ModelsRead("ctx.models.read", ModelsRead) {},
    ModelsSelect("ctx.models.select", ModelsSelect) { model: Token },
    // The launch identifies an exact, host-prepared request. No executable, argv, env or cwd.
    ProcessLaunch("ctx.process.launch", ProcessLaunch) { launch: Token },
    ProcessControl("ctx.process.control", ProcessControl) { process: Token, action: ProcessAction },
    UiNotify("ctx.ui.notify", Ui) {
        #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_UI_TEXT)))]
        text: String,
    },
    UiConfirm("ctx.ui.confirm", Ui) {
        #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_UI_TEXT)))]
        prompt: String,
    },
    UiSelect("ctx.ui.select", Ui) {
        #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_UI_TEXT)))]
        prompt: String,
        #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_CHOICES)))]
        choices: Vec<Token>,
    },
}

// Public success DTOs are decoded *after* correlation with the pending child request ID.
// Every reply echoes its invocation. Variable payloads are confined to their registered
// schema slots; a generic JSON body is never an entire success contract.
macro_rules! reply {
    ($name:ident { $($(#[$attr:meta])* $field:ident: $ty:ty),* $(,)? }) => {
        #[derive(Clone, Debug, Serialize, Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            pub invocation: Token,
            $($(#[$attr])* pub $field: $ty,)*
        }
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ToolView {
    Registered,
    Callable,
    Visible,
}

reply!(ToolListReply {
    view: ToolView,
    #[cfg_attr(feature = "schema", schemars(length(max = MAX_TOOLS)))]
    tools: Vec<DefinitionRef>,
});
reply!(ToolCallReply {
    tool: DefinitionRef,
    receipt: Token,
    output: Body
});
reply!(StateGetReply {
    key: Token,
    seq: DecimalU64,
    value: Body
});
reply!(StateAppendReply {
    key: Token,
    seq: DecimalU64
});

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TypedEventItem {
    pub id: Token,
    /// Registered payload: object, at most 4096 compact JSON bytes and depth 8.
    pub data: Body,
}
reply!(EventsReadReply {
    event: DefinitionRef, after: Token, cursor: Token,
    #[cfg_attr(feature = "schema", schemars(length(max = MAX_EVENTS)))]
    events: Vec<TypedEventItem>,
});
reply!(EventsPublishReply {
    event: DefinitionRef,
    id: Token
});

/// Only public scalar values. The owner must refuse a Secret definition *before*
/// resolving/encoding it; no field in this protocol authorizes Vault access.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum PublicSetting {
    Boolean(bool),
    /// Exactly representable by a JSON client using binary64.
    Integer(
        #[cfg_attr(feature = "schema", schemars(range(min = MIN_SAFE_INTEGER, max = MAX_SAFE_INTEGER)))]
         i64,
    ),
    Text(#[cfg_attr(feature = "schema", schemars(length(max = MAX_SETTING_TEXT)))] String),
}
impl PublicSetting {
    /// Validate a host-released scalar before sizing or serializing its reply.
    pub fn validate(&self) -> Result<(), ValidationError> {
        require(
            match self {
                Self::Text(s) => s.len() <= MAX_SETTING_TEXT && !s.chars().any(char::is_control),
                Self::Integer(n) => (MIN_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(n),
                Self::Boolean(_) => true,
            },
            "invalid public setting value",
        )
    }
}
reply!(SettingsGetReply {
    key: Token,
    // Explicit null means unset; a missing result member is not success.
    #[serde(deserialize_with = "Deserialize::deserialize")]
    value: Option<PublicSetting>,
});
reply!(ModelsReadReply {
    #[cfg_attr(feature = "schema", schemars(length(max = MAX_CHOICES)))]
    models: Vec<Token>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    selected: Option<Token>,
});
reply!(ModelsSelectReply { model: Token });
reply!(ProcessLaunchReply {
    launch: Token,
    process: Token
});
reply!(ProcessControlReply {
    process: Token,
    action: ProcessAction,
    receipt: Token
});
reply!(UiNotifyReply { receipt: Token });
reply!(UiConfirmReply { confirmed: bool });
reply!(UiSelectReply {
    #[serde(deserialize_with = "Deserialize::deserialize")]
    selected: Option<Token>,
});

fn require(ok: bool, reason: &'static str) -> Result<(), ValidationError> {
    if ok {
        Ok(())
    } else {
        Err(ValidationError(reason))
    }
}

fn tool_list(tools: &[DefinitionRef]) -> bool {
    let mut seen = BTreeSet::new();
    tools.len() <= MAX_TOOLS
        && tools
            .iter()
            .all(|t| t.role == Role::Tool && seen.insert((t.owner.as_str(), t.id.as_str())))
}

fn choices_ok(choices: &[Token]) -> bool {
    let mut seen = BTreeSet::new();
    choices.len() <= MAX_CHOICES && choices.iter().all(|t| seen.insert(t.as_str()))
}

fn ui_text(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_UI_TEXT
        && !s.chars().any(|c| c.is_control() && c != '\n' && c != '\t')
}

fn event_data(data: &Body) -> bool {
    // R6 custom Event data is a JSON object, canonical encoding <= 4096 bytes, depth <= 8.
    fn shallow(v: &Value, depth: u8) -> bool {
        depth <= 8
            && match v {
                Value::Object(map) => map.values().all(|v| shallow(v, depth + 1)),
                Value::Array(a) => a.iter().all(|v| shallow(v, depth + 1)),
                _ => true,
            }
    }
    let v = data.get();
    v.is_object() && shallow(v, 0) && crate::bounded_json::encoded_size(v, 4096).is_ok()
}

impl PortCall {
    pub fn validate(&self) -> Result<(), ValidationError> {
        match self {
            Self::ToolsCall {
                tool, arguments, ..
            } => require(
                tool.role == Role::Tool && arguments.get().is_object(),
                "tool call requires a tool and an arguments object",
            ),
            Self::ToolsSetVisible { tools, .. } => {
                require(tool_list(tools), "invalid visible tool selection")
            }
            Self::StateAppend { expected_seq, .. } => require(
                expected_seq.get() < u64::MAX,
                "state sequence cannot advance",
            ),
            Self::EventsRead { event, limit, .. } => require(
                event.role == Role::Event && (1..=MAX_EVENTS).contains(&usize::from(*limit)),
                "invalid typed event read",
            ),
            Self::EventsPublish { event, data, .. } => require(
                event.role == Role::Event && event_data(data),
                "invalid typed event publication",
            ),
            Self::UiNotify { text, .. } | Self::UiConfirm { prompt: text, .. } => {
                require(ui_text(text), "invalid UI text")
            }
            Self::UiSelect {
                prompt, choices, ..
            } => require(
                ui_text(prompt) && !choices.is_empty() && choices_ok(choices),
                "invalid UI choices or prompt",
            ),
            Self::ToolsRegistered { .. }
            | Self::ToolsCallable { .. }
            | Self::ToolsVisible { .. }
            | Self::StateGet { .. }
            | Self::SettingsGet { .. }
            | Self::ModelsRead { .. }
            | Self::ModelsSelect { .. }
            | Self::ProcessLaunch { .. }
            | Self::ProcessControl { .. } => Ok(()),
        }
    }

    /// Check a success body against the exact pending call. This checks the wire
    /// projection, not the owner's authorization, schema-specific semantics or receipt custody.
    pub fn validate_reply(&self, result: &Body) -> Result<(), ValidationError> {
        self.validate()?;
        require(
            result.get().get("invocation").and_then(Value::as_str)
                == Some(self.invocation().as_str()),
            "ctx reply invocation mismatch",
        )?;
        // Round-trip the bounded DTO as well: serde accepts positional arrays for
        // some derived structs, but those are not ABI-3 objects (even when nested).
        fn decode<T: serde::de::DeserializeOwned + Serialize>(
            body: &Body,
        ) -> Result<T, ValidationError> {
            let t = T::deserialize(body.get())
                .map_err(|_| ValidationError("invalid ctx result shape"))?;
            require(
                serde_json::to_value(&t).is_ok_and(|v| v == *body.get()),
                "noncanonical ctx result shape",
            )?;
            Ok(t)
        }
        let check_tools =
            |view, selected: Option<&[DefinitionRef]>| -> Result<bool, ValidationError> {
                let r: ToolListReply = decode(result)?;
                Ok(r.view == view
                    && tool_list(&r.tools)
                    && selected.is_none_or(|tools| {
                        r.tools.len() == tools.len() && tools.iter().all(|t| r.tools.contains(t))
                    }))
            };
        let ok = match self {
            Self::ToolsRegistered { .. } => check_tools(ToolView::Registered, None)?,
            Self::ToolsCallable { .. } => check_tools(ToolView::Callable, None)?,
            Self::ToolsVisible { .. } => check_tools(ToolView::Visible, None)?,
            Self::ToolsSetVisible { tools, .. } => check_tools(ToolView::Visible, Some(tools))?,
            Self::ToolsCall { tool, .. } => decode::<ToolCallReply>(result)?.tool == *tool,
            Self::StateGet { key, .. } => {
                decode::<StateGetReply>(result)?.key.as_str() == key.as_str()
            }
            Self::StateAppend {
                key, expected_seq, ..
            } => {
                let r: StateAppendReply = decode(result)?;
                r.key.as_str() == key.as_str()
                    && expected_seq.get().checked_add(1) == Some(r.seq.get())
            }
            Self::EventsRead {
                event,
                after,
                limit,
                ..
            } => {
                let r: EventsReadReply = decode(result)?;
                let mut seen = BTreeSet::new();
                r.event == *event
                    && r.after.as_str() == after.as_str()
                    && r.cursor.as_str() != "now"
                    && r.events.len() <= usize::from(*limit)
                    && r.events
                        .iter()
                        .all(|e| seen.insert(e.id.as_str()) && event_data(&e.data))
            }
            Self::EventsPublish { event, .. } => {
                decode::<EventsPublishReply>(result)?.event == *event
            }
            Self::SettingsGet { key, .. } => {
                let r: SettingsGetReply = decode(result)?;
                r.key.as_str() == key.as_str()
                    && r.value
                        .as_ref()
                        .is_none_or(|value| value.validate().is_ok())
            }
            Self::ModelsRead { .. } => {
                let r: ModelsReadReply = decode(result)?;
                choices_ok(&r.models)
                    && r.selected
                        .as_ref()
                        .is_none_or(|s| r.models.iter().any(|m| m.as_str() == s.as_str()))
            }
            Self::ModelsSelect { model, .. } => {
                decode::<ModelsSelectReply>(result)?.model.as_str() == model.as_str()
            }
            Self::ProcessLaunch { launch, .. } => {
                decode::<ProcessLaunchReply>(result)?.launch.as_str() == launch.as_str()
            }
            Self::ProcessControl {
                process, action, ..
            } => {
                let r: ProcessControlReply = decode(result)?;
                r.process.as_str() == process.as_str() && r.action == *action
            }
            Self::UiNotify { .. } => {
                decode::<UiNotifyReply>(result)?;
                true
            }
            Self::UiConfirm { .. } => {
                decode::<UiConfirmReply>(result)?;
                true
            }
            Self::UiSelect { choices, .. } => decode::<UiSelectReply>(result)?
                .selected
                .as_ref()
                .is_none_or(|s| choices.iter().any(|c| c.as_str() == s.as_str())),
        };
        require(
            ok,
            "ctx result exceeds bound or disagrees with pending call",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn call(method: &str, params: Value) -> Result<PortCall, serde_json::Error> {
        serde_json::from_value(json!({"method": method, "params": params}))
    }

    fn accepts(call: &PortCall, result: Value) -> bool {
        Body::new(result).is_ok_and(|body| call.validate_reply(&body).is_ok())
    }

    #[test]
    fn scope_and_state_fence_are_exact() {
        let p = json!({"invocation":"i", "key":"review-preferences"});
        let read = call("ctx.state.get", p.clone()).unwrap();
        assert_eq!(read.invocation().as_str(), "i");
        assert!(read.port().is_read_only());
        assert!(accepts(
            &read,
            json!({"invocation":"i","key":"review-preferences","seq":"0","value":null})
        ));
        assert!(!accepts(
            &read,
            json!({"invocation":"j","key":"review-preferences","seq":"0","value":null})
        ));
        assert!(call("ctx.agent.get", p).is_err());
        assert!(call(
            "ctx.state.get",
            json!({"invocation":"i","key":"k","agent":"other"})
        )
        .is_err());
        let mut p = json!({"invocation":"i","key":"k","expected_seq":"10","value":false});
        let append = call("ctx.state.append", p.clone()).unwrap();
        assert!(!append.port().is_read_only());
        assert!(accepts(
            &append,
            json!({"invocation":"i","key":"k","seq":"11"})
        ));
        assert!(!accepts(
            &append,
            json!({"invocation":"i","key":"k","seq":"12"})
        ));
        assert!(!accepts(
            &append,
            json!({"invocation":"i","key":"other","seq":"11"})
        ));
        p["expected_seq"] = Value::Null;
        assert!(call("ctx.state.append", p.clone()).is_err());
        p.as_object_mut().unwrap().remove("expected_seq");
        assert!(call("ctx.state.append", p).is_err());
    }

    fn definition(role: Role) -> DefinitionRef {
        DefinitionRef {
            owner: Token::new("owner").unwrap(),
            role,
            id: Token::new("item").unwrap(),
            revision: Token::new("r1").unwrap(),
            contract_version: std::num::NonZeroU32::MIN,
        }
    }

    #[test]
    fn visibility_acknowledges_exact_set_not_just_names() {
        let tool = definition(Role::Tool);
        let set = call(
            "ctx.tools.set_visible",
            json!({"invocation":"i","tools":[tool]}),
        )
        .unwrap();
        let mut r = json!({"invocation":"i","view":"visible","tools":[tool]});
        assert!(accepts(&set, r.clone()));
        r["tools"][0]["revision"] = json!("r2");
        assert!(!accepts(&set, r));
        assert!(call(
            "ctx.tools.set_visible",
            json!({"invocation":"i","tools":[tool,tool]})
        )
        .unwrap()
        .validate()
        .is_err());
    }

    #[test]
    fn event_page_is_bounded_and_correlated() {
        let e = definition(Role::Event);
        let read = call(
            "ctx.events.read",
            json!({"invocation":"i","event":e,"after":"a","limit":1}),
        )
        .unwrap();
        let item = json!({"id":"fact","data":{"value":7}});
        let mut page = json!({"invocation":"i","event":e,"after":"a","cursor":"b","events":[item]});
        assert!(accepts(&read, page.clone()));
        page["events"] = json!([item, item]);
        assert!(!accepts(&read, page.clone()));
        page["events"] = json!([]);
        page["after"] = json!("other");
        assert!(!accepts(&read, page));
        let nested = (0..9).fold(Value::Null, |v, _| json!({"v":v}));
        let publish = call(
            "ctx.events.publish",
            json!({"invocation":"i","event":e,"data":nested}),
        );
        assert!(!publish.is_ok_and(|c| c.validate().is_ok()));
    }

    #[test]
    fn no_generic_settings_or_ambient_process_protocol() {
        let get = call("ctx.settings.get", json!({"invocation":"i","key":"theme"})).unwrap();
        assert!(accepts(
            &get,
            json!({"invocation":"i","key":"theme","value":null})
        ));
        assert!(!accepts(&get, json!({"invocation":"i","key":"theme"})));
        assert!(!accepts(
            &get,
            json!({"invocation":"i","key":"theme","value":{"secret":"x"}})
        ));
        assert!(call(
            "ctx.process.launch",
            json!({"invocation":"i","launch":"p","command":"x"})
        )
        .is_err());
        let stop = call(
            "ctx.process.control",
            json!({"invocation":"i","process":"p","action":"stop"}),
        )
        .unwrap();
        assert!(accepts(
            &stop,
            json!({"invocation":"i","process":"p","action":"stop","receipt":"r"})
        ));
        assert!(!accepts(
            &stop,
            json!({"invocation":"i","process":"p","action":"stop","receipt":"r","terminated":true})
        ));
    }

    #[test]
    fn ui_and_model_selections_must_be_offered() {
        let ui = call(
            "ctx.ui.select",
            json!({"invocation":"i","prompt":"Choose","choices":["a"]}),
        )
        .unwrap();
        assert!(!ui.port().is_read_only());
        assert!(accepts(&ui, json!({"invocation":"i","selected":"a"})));
        assert!(!accepts(&ui, json!({"invocation":"i","selected":"b"})));
        let models = call("ctx.models.read", json!({"invocation":"i"})).unwrap();
        assert!(!accepts(
            &models,
            json!({"invocation":"i","models":[],"selected":"a"})
        ));
        assert!(!accepts(
            &models,
            json!({"invocation":"i","models":["a","a"],"selected":null})
        ));
    }
}
