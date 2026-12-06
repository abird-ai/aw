//! Inspect resources retain an address and read parameters, never their contents.
use super::{internal_id, tool_name, ExportProfile};
use aw_control::{
    AgentRef, Call, ControlError, ErrorCode, GetAgentRequest, GetJobRequest, Outcome, Request,
    Response, ResultValue,
};
use rmcp::{
    model::{
        CacheScope, ErrorData, PaginatedRequestParams, ProtocolVersion, ReadResourceResult,
        Resource, ResourceContents, Tool,
    },
    service::RequestContext,
    RoleServer,
};

// SEP-2549 is not part of the 2025 wire shape. Never advertise a fresh cached snapshot.
pub(super) fn cache_policy(
    context: &RequestContext<RoleServer>,
) -> (Option<u64>, Option<CacheScope>) {
    if context.protocol_version() == Some(ProtocolVersion::V_2026_07_28) {
        (Some(0), Some(CacheScope::Private))
    } else {
        (None, None)
    }
}

pub(super) fn only_page(request: Option<PaginatedRequestParams>) -> Result<(), ErrorData> {
    if request.is_some_and(|params| params.cursor.is_some()) {
        Err(ErrorData::invalid_params(
            "AW resource catalog has no cursor",
            None,
        ))
    } else {
        Ok(())
    }
}

pub(super) struct Projection {
    pub descriptor: Resource,
    read: Call,
}

impl Projection {
    pub fn catalog(profile: ExportProfile, origin: AgentRef, tools: &[Tool]) -> Vec<Self> {
        if profile != ExportProfile::Inspect {
            return vec![];
        }
        [
            (
                "aw://origin/agent",
                Call::AgentsGet(GetAgentRequest {
                    agent_ref: origin.clone(),
                }),
            ),
            (
                "aw://origin/job",
                Call::JobsGet(GetJobRequest {
                    target: origin.into(),
                    after: None,
                    wait_ms: 0,
                }),
            ),
        ]
        .into_iter()
        .filter(|(_, call)| {
            tools
                .iter()
                .any(|tool| tool.name == tool_name(call.method()))
        })
        .map(|(uri, read)| Self {
            descriptor: Resource::new(uri, tool_name(read.method()))
                .with_mime_type("application/json"),
            read,
        })
        .collect()
    }

    pub fn request(&self) -> Request {
        Request::new(internal_id(), self.read.clone(), None).expect("bound resource read is valid")
    }

    pub fn project(
        &self,
        response: Response,
        context: &RequestContext<RoleServer>,
    ) -> Result<ReadResourceResult, ErrorData> {
        // Control already validated the exact target and bound the original public DTO.
        let text = match (&self.read, response.outcome) {
            (Call::AgentsGet(_), Outcome::Result(ResultValue::AgentsGet(view))) => {
                serde_json::to_string(&view)
            }
            (Call::JobsGet(_), Outcome::Result(ResultValue::JobsGet(snapshot))) => {
                serde_json::to_string(&snapshot)
            }
            (_, Outcome::Result(_)) => {
                return Err(ErrorData::internal_error(
                    "Unexpected AW resource result",
                    None,
                ))
            }
            (_, Outcome::Error(error)) => return Err(read_error(error)),
        }
        .map_err(|_| ErrorData::internal_error("Cannot encode AW resource", None))?;
        let mut result = ReadResourceResult::new(vec![ResourceContents::text(
            text,
            self.descriptor.uri.clone(),
        )
        .with_mime_type("application/json")]);
        (result.ttl_ms, result.cache_scope) = cache_policy(context);
        if !aw_tools::budget::json_len(&result).is_ok_and(|len| len <= super::MAX_TOOL_RESULT_BYTES)
        {
            return Err(ErrorData::internal_error(
                "AW resource exceeds the MCP result limit",
                None,
            ));
        }
        Ok(result)
    }
}

pub(super) fn missing() -> ErrorData {
    ErrorData::resource_not_found("AW resource not found or inaccessible", None)
}

pub(super) fn read_error(error: ControlError) -> ErrorData {
    match error.code {
        ErrorCode::PermissionDenied
        | ErrorCode::NotFoundOrInaccessible
        | ErrorCode::Unsupported => missing(),
        // Control messages are bounded public diagnostics, not native Store errors.
        _ => ErrorData::internal_error(error.message, None),
    }
}
