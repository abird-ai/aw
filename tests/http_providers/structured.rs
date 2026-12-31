use super::{
    compaction::Echo, config, messages_sse as messages, pending, script, sse, Duration,
    HttpProvider,
};
use aw_agent_core::{
    Agent, AgentEvent, AgentOptions, OutputSchema, PrincipalId, StructuredAnswer, ToolEffect,
    ToolPolicy, ToolSource, TurnOptions,
};
use config::{Protocol, ProviderKind, RequestOptions};
use serde_json::json;
use std::sync::Arc;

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

#[test]
fn selected_codec_checks_nested_assertions_before_dispatch() {
    let schema = json!({
        "type":"object","required":["pattern"],"additionalProperties":false,
        "properties":{"pattern":{"type":"array","items":{"anyOf":[
            {"type":"integer","minimum":1},{"type":"null"}
        ]}}}
    });
    let check = |kind: ProviderKind, schema: &serde_json::Value| {
        let profile = config::Profile::for_endpoint(kind, "https://example.invalid");
        let mut options = TurnOptions::default().with_generation(RequestOptions {
            schema_protocol: Some(kind.protocol()),
            ..Default::default()
        });
        options.output_schema =
            Some(OutputSchema::from_slice(schema.to_string().as_bytes()).unwrap());
        profile.validate_turn_options(&options)
    };
    check(ProviderKind::Gemini, &schema).unwrap();
    assert!(check(ProviderKind::Anthropic, &schema).is_err());
    let mut with_length = schema;
    with_length["properties"]["pattern"]["items"]["anyOf"][1] =
        json!({"type":"string","minLength":1});
    assert!(check(ProviderKind::Gemini, &with_length).is_err());
    check(ProviderKind::Openai, &with_length).unwrap();
}

fn value_schema() -> aw::Result<OutputSchema> {
    OutputSchema::from_slice(
        br#"{"type":"object","properties":{"value":{"type":"integer"}},"required":["value"],"additionalProperties":false}"#,
    )
}

fn echo_agent(profile: config::Profile) -> aw::Result<Agent> {
    let http = HttpProvider::new(profile, Duration::from_secs(3))?;
    let mut policy = ToolPolicy::default();
    policy.permit_host(PrincipalId::new("local")?, "echo", &ToolEffect::Unknown)?;
    Agent::builder(Arc::new(http), AgentOptions::new("work", "writer"))
        .tool_policy(policy)
        .tool(Echo)
        .build()
}

#[tokio::test]
async fn ollama_rejects_incompatible_tool_history_before_started() -> aw::Result<()> {
    let reply = |message| {
        let body = json!({"message":message,"done":true,"done_reason":"stop"});
        (
            200,
            "application/x-ndjson",
            format!("{body}\n").into_bytes(),
        )
    };
    let (base, _) = script(vec![
        reply(json!({"tool_calls":[{"function":{"name":"echo","arguments":{}}}]})),
        reply(json!({"content":"done"})),
        reply(json!({"content":r#"{"value":1}"#})),
    ])
    .await;
    let profile = config::Profile::for_endpoint(ProviderKind::Ollama, base);
    let mut agent = echo_agent(profile.clone())?;
    let first = agent.prompt("echo", pending(), |_| Ok(())).await?;
    assert_eq!(first.answer, "done");
    assert_eq!(first.tool_records.len(), 1);
    let actor = agent.actor().clone();
    agent.revoke_registered_source_tool(&actor, "echo", &ToolSource::trusted_host())?;
    assert!(agent.tool_specs().is_empty());

    let dir = super::test_support::temp_dir("no-ollama-tools");
    let cache = aw::catalog::Cache::at(&dir);
    let mut info = aw::catalog::ModelInfo::configured("writer".into());
    info.origin = aw::catalog::ModelOrigin::ProviderDiscovery;
    info.supports_tools = Some(false);
    cache.store(
        &profile,
        vec![info],
        std::time::UNIX_EPOCH.elapsed().unwrap().as_secs(),
    )?;
    let admitted = cache.admit_request(&profile, "writer", Default::default())?;
    std::fs::remove_dir_all(dir)?;

    let schema = value_schema()?;
    let mut options = TurnOptions::default().with_generation(RequestOptions {
        schema_protocol: Some(Protocol::Ollama),
        ..Default::default()
    });
    options.output_schema = Some(schema.clone());
    let next = agent.next_turn_id();
    let no_tools = TurnOptions::default().with_generation(admitted);
    for request in [&no_tools, &options] {
        let result = agent
            .generate(request.generate("answer"), pending(), |event| {
                assert!(!matches!(event, AgentEvent::Started { .. }));
            })
            .await;
        assert!(result.is_err());
        assert_eq!(agent.next_turn_id(), next);
    }

    agent.reset()?;
    let turn = agent
        .generate(options.generate("answer"), pending(), |_| {})
        .await?
        .into_turn();
    assert_eq!(
        schema.answer(&turn),
        Some(StructuredAnswer::Validated(json!({"value":1})))
    );
    Ok(())
}

#[tokio::test]
async fn responses_aggregate_refusal_suppresses_a_confirmed_call() -> aw::Result<()> {
    let call = json!({
        "type":"function_call","id":"fc","call_id":"call","name":"echo","arguments":"{}","status":"completed"
    });
    let done = json!({"type":"response.output_item.done","output_index":0,"item":call});
    let refusal = json!({
        "type":"message","role":"assistant","content":[{"type":"refusal","refusal":"declined"}]
    });
    let completed = json!({"type":"response.completed","response":{
        "status":"completed","output":[call, refusal],"usage":{"input_tokens":7,"output_tokens":2}
    }});
    let stream = format!("data: {done}\n\ndata: {completed}\n\n");
    let (base, mut requests) = script(vec![
        (200, "text/event-stream", stream.into_bytes()),
        super::compaction::answer(r#"{"value":1}"#),
    ])
    .await;
    let (mut agent, rx) = super::metered_echo_agent(ProviderKind::OpenaiResponses, base)?;
    let schema = value_schema()?;
    let result = agent
        .generate(
            aw_agent_core::Generate::text("go").schema(&schema),
            pending(),
            |_| {},
        )
        .await?;
    assert!(result.answer().is_none());
    let turn = result.into_turn();
    let (_, body) = requests[0].try_recv().unwrap();
    assert_eq!(body["tools"][0]["name"], "echo");
    assert_eq!(body["text"]["format"]["strict"], true);
    assert_eq!(turn.outcome, super::Outcome::Incomplete);
    assert_eq!(schema.answer(&turn), Some(StructuredAnswer::Refused));
    assert_eq!(turn.invocations.len(), 1);
    assert!(turn.tool_records.is_empty());
    assert!(requests[1].try_recv().is_err());

    let usage = turn.meta.unwrap().usage;
    assert_eq!(usage.input_tokens, Some(7));
    assert_eq!(usage.output_tokens, Some(2));
    let report = rx.try_recv().unwrap();
    assert_eq!(report.outcome, aw::metering::Outcome::Terminal);
    assert_eq!(report.observation.usage.totals, usage);
    assert!(!report.observation.invalid_usage);
    assert!(rx.try_recv().is_err());
    Ok(())
}

#[tokio::test]
async fn messages_schema_requires_tool_input_before_dispatch() -> aw::Result<()> {
    let call = json!({"type":"tool_use","id":"a","name":"echo"});
    let after = messages(json!({"type":"text","text":r#"{"value":1}"#}), "end_turn");
    let (base, mut requests) = script(vec![
        (200, "text/event-stream", messages(call, "tool_use")),
        (200, "text/event-stream", after),
    ])
    .await;
    let profile = config::Profile::for_endpoint(ProviderKind::Anthropic, base);
    let mut agent = echo_agent(profile)?;
    let mut options = TurnOptions::default().with_generation(RequestOptions {
        schema_protocol: Some(Protocol::Messages),
        ..Default::default()
    });
    options.output_schema = Some(value_schema()?);
    let turn = agent
        .generate(options.generate("go"), pending(), |_| {})
        .await?
        .into_turn();
    let (_, body) = requests[0].try_recv().unwrap();
    assert_eq!(body["tools"][0]["name"], "echo");
    assert_eq!(body["output_config"]["format"]["type"], "json_schema");
    assert_eq!(turn.outcome, super::Outcome::Failed);
    assert!(turn.tool_records.is_empty());
    assert_eq!(turn.invocations.len(), 1);
    assert!(requests[1].try_recv().is_err());
    Ok(())
}

#[tokio::test]
async fn empty_structured_answer_cannot_reuse_json_from_a_tool_round() -> aw::Result<()> {
    let progress = r#"{"value":1}"#;
    let delta = json!({"choices":[{"delta":{"content":progress}}]});
    let first = [format!("data: {delta}\n\n").into_bytes(), chat_call(None)].concat();
    let (base, _) = script(vec![
        (200, "text/event-stream", first),
        (200, "text/event-stream", sse("")),
    ])
    .await;
    let mut agent = echo_agent(config::Profile::for_endpoint(ProviderKind::Openai, base))?;
    let schema = value_schema()?;
    let mut options = TurnOptions::default().with_generation(RequestOptions {
        schema_protocol: Some(Protocol::Chat),
        ..Default::default()
    });
    options.output_schema = Some(schema.clone());
    let turn = agent
        .generate(options.generate("go"), pending(), |_| {})
        .await?
        .into_turn();
    assert_eq!(turn.invocations.len(), 2);
    assert_eq!(turn.context_messages[1].content, progress);
    assert_eq!(turn.context_messages[2].content, "from-tool");
    assert_eq!(turn.meta.as_ref().unwrap().finish_reason, "stop");
    assert_eq!(turn.outcome, super::Outcome::Failed);
    assert!(turn.answer.is_empty());
    assert_eq!(schema.answer(&turn), Some(StructuredAnswer::Invalid));
    Ok(())
}

#[tokio::test]
async fn native_schema_spans_tools_but_not_the_next_turn() -> aw::Result<()> {
    let schema = value_schema()?;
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
        let mut agent = echo_agent(profile)?;
        let turn = agent
            .generate(options.generate("go"), pending(), |_| {})
            .await?
            .into_turn();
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
            .generate(options.generate("decline"), pending(), |_| {})
            .await?
            .into_turn();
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
