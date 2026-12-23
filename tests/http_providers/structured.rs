use super::{compaction::Echo, config, pending, script, sse, Duration, HttpProvider, Value};
use aw_agent_core::{
    Agent, AgentOptions, OutputSchema, PrincipalId, StructuredAnswer, ToolEffect, ToolPolicy,
    TurnOptions,
};
use config::{Protocol, ProviderKind, RequestOptions};
use serde_json::json;
use std::sync::Arc;

fn messages(block: Value, stop: &str) -> Vec<u8> {
    [
        json!({"type":"message_start","message":{"type":"message","role":"assistant","model":"writer","usage":{"input_tokens":7}}}),
        json!({"type":"content_block_start","index":0,"content_block":block}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":stop},"usage":{"output_tokens":2}}),
        json!({"type":"message_stop"}),
    ].iter().map(|event| format!("data: {event}\n\n")).collect::<String>().into_bytes()
}

fn chat_call(refusal: Option<&str>) -> Vec<u8> {
    let call = json!({"choices":[{"delta":{"refusal":refusal,
        "tool_calls":[{"index":0,"id":"a","type":"function","function":{"name":"echo","arguments":"{}"}}]
    },"finish_reason":"tool_calls"}]});
    format!("data: {call}\n\ndata: {{\"choices\":[],\"usage\":{{\"prompt_tokens\":7,\"completion_tokens\":2}}}}\n\ndata: [DONE]\n\n").into_bytes()
}

#[test]
fn strict_schema_does_not_override_endpoint_or_dialect_limits() {
    for name in ["ollama-cloud", "deepseek", "ollama-anthropic"] {
        let profile = config::Preset::named(name).unwrap().profile();
        let request = RequestOptions {
            schema_protocol: Some(profile.kind.protocol()),
            ..Default::default()
        };
        assert!(
            profile.resolve_request("writer", &request).is_err(),
            "{name}"
        );
    }
}

#[tokio::test]
async fn native_schema_spans_tools_but_not_the_next_turn() -> aw::Result<()> {
    let schema = OutputSchema::from_slice(
        br#"{"type":"object","properties":{"value":{"type":"integer"}},"required":["value"],"additionalProperties":false}"#,
    )?;
    let valid = r#"{"value":1}"#;
    let call = json!({"type":"tool_use","id":"a","name":"echo","input":{}});
    let text = |s| messages(json!({"type":"text","text":s}), "end_turn");
    for (kind, replies) in [
        (
            ProviderKind::Openai,
            [
                chat_call(None),
                sse(valid),
                sse("plain"),
                chat_call(Some("withheld")),
            ],
        ),
        (
            ProviderKind::Anthropic,
            [
                messages(call.clone(), "tool_use"),
                text(valid),
                text("plain"),
                messages(call, "refusal"),
            ],
        ),
    ] {
        let (base, requests) = script(
            replies
                .into_iter()
                .map(|body| (200, "text/event-stream", body))
                .collect(),
        )
        .await;
        let profile = config::Profile::for_endpoint(kind, base);
        let request = RequestOptions {
            schema_protocol: Some(kind.protocol()),
            reasoning_effort: Some(config::ReasoningEffort::High),
            ..Default::default()
        };
        let mut options = TurnOptions::default().with_generation(request);
        assert!(profile.validate_model_options("writer", &options).is_err());
        options.output_schema = Some(schema.clone());
        assert!(profile
            .validate_model_options(
                "writer",
                &options.clone().with_generation(RequestOptions::default())
            )
            .is_err());
        profile.validate_model_options("writer", &options)?;
        let http = HttpProvider::new(profile, Duration::from_secs(3))?;
        let mut policy = ToolPolicy::default();
        policy.permit_host(PrincipalId::new("local")?, "echo", &ToolEffect::Unknown)?;
        let mut agent = Agent::builder(Arc::new(http), AgentOptions::new("work", "writer"))
            .tool_policy(policy)
            .tool(Echo)
            .build()?;
        let turn = agent
            .prompt_with_options("go", &options, pending(), |_| Ok(()))
            .await?;
        assert_eq!(
            schema.answer(&turn),
            Some(StructuredAnswer::Validated(json!({"value":1}))),
            "{kind:?}: {:?}",
            turn.error
        );
        assert_eq!(
            agent.prompt("next", pending(), |_| Ok(())).await?.answer,
            "plain"
        );
        let refused = agent
            .prompt_with_options("decline", &options, pending(), |_| Ok(()))
            .await?;
        assert_eq!(
            schema.answer(&refused),
            Some(StructuredAnswer::Refused),
            "{kind:?}: {:?}",
            refused.error
        );
        assert_eq!(refused.meta.unwrap().usage.output_tokens, Some(2));
        for (i, request) in requests.into_iter().enumerate() {
            let (_, body) = request.await.unwrap();
            let field = if kind.protocol() == Protocol::Chat {
                "response_format"
            } else {
                "output_config"
            };
            if i == 2 {
                assert!(body.get(field).is_none());
            } else if kind.protocol() == Protocol::Chat {
                assert_eq!(
                    body[field],
                    json!({"type":"json_schema","json_schema":{"name":"answer","strict":true,"schema":schema.schema()}})
                );
            } else {
                assert_eq!(
                    body[field],
                    json!({"effort":"high","format":{"type":"json_schema","schema":schema.schema()}})
                );
            }
        }
    }
    Ok(())
}
