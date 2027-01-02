//! Actual loopback HTTP integration fixtures. No provider accounts are used.
use aw::{
    config,
    conversation::{Conversation, Outcome},
    provider::HttpProvider,
};
use aw_agent_core::{ModelCall, ModelOutput};
use serde_json::Value;
use std::{future::pending, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
};

#[path = "http_providers/compaction.rs"]
mod compaction;

#[cfg(feature = "structured-output")]
#[path = "http_providers/structured.rs"]
mod structured;

#[path = "../src/test_support.rs"]
mod test_support;

type Request = oneshot::Receiver<(String, Value)>;

async fn fixture(
    status: u16,
    content_type: &str,
    body: Vec<u8>,
) -> (String, oneshot::Receiver<(String, Value)>) {
    let (base, mut requests) = script(vec![(status, content_type, body)]).await;
    (base, requests.pop().unwrap())
}

async fn script(responses: Vec<(u16, &str, Vec<u8>)>) -> (String, Vec<Request>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (send, receive): (Vec<_>, Vec<_>) = responses
        .into_iter()
        .map(|(status, kind, body)| {
            let (tx, rx) = oneshot::channel();
            ((status, kind.to_owned(), body, tx), rx)
        })
        .unzip();
    tokio::spawn(async move {
        for (status, content_type, body, tx) in send {
            if let Some((socket, headers, request)) = accept_request(&listener).await {
                let _ = tx.send((headers, request));
                reply(socket, status, &content_type, &body).await;
            }
        }
    });
    (format!("http://{addr}"), receive)
}

async fn accept_request(listener: &TcpListener) -> Option<(TcpStream, String, Value)> {
    let (mut socket, _) = listener.accept().await.unwrap();
    let mut request = Vec::new();
    let mut buffer = [0u8; 1024];
    loop {
        let n = socket.read(&mut buffer).await.unwrap();
        if n == 0 {
            return None;
        }
        request.extend_from_slice(&buffer[..n]);
        assert!(request.len() < 2 * 1024 * 1024);
        if let Some(end) = request.windows(4).position(|x| x == b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&request[..end]);
            let len = headers
                .lines()
                .find_map(|l| {
                    l.split_once(':')
                        .filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                        .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                })
                .unwrap();
            if request.len() >= end + 4 + len {
                let value: Value =
                    serde_json::from_slice(&request[end + 4..end + 4 + len]).unwrap();
                return Some((socket, headers.into_owned(), value));
            }
        }
    }
}

async fn reply(mut socket: TcpStream, status: u16, content_type: &str, body: &[u8]) {
    let header=format!("HTTP/1.1 {status} fixture\r\nContent-Type: {content_type}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n");
    if socket.write_all(header.as_bytes()).await.is_err() {
        return;
    }
    // Small chunks include splits inside JSON and multibyte UTF-8.
    for part in body.chunks(7) {
        if socket
            .write_all(format!("{:x}\r\n", part.len()).as_bytes())
            .await
            .is_err()
        {
            return;
        }
        if socket.write_all(part).await.is_err() {
            return;
        }
        if socket.write_all(b"\r\n").await.is_err() {
            return;
        }
        tokio::task::yield_now().await;
    }
    let _ = socket.write_all(b"0\r\n\r\n").await;
}
fn messages_sse(block: Value, stop: &str) -> Vec<u8> {
    messages_sse_with_usage(
        block,
        stop,
        serde_json::json!({"input_tokens":7}),
        serde_json::json!({"output_tokens":2}),
        true,
    )
}

fn messages_sse_with_usage(
    block: Value,
    stop: &str,
    usage: Value,
    final_usage: Value,
    close_block: bool,
) -> Vec<u8> {
    use serde_json::json;
    [
        json!({"type":"message_start","message":{"type":"message","role":"assistant","model":"writer","usage":usage}}),
        json!({"type":"content_block_start","index":0,"content_block":block}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":stop},"usage":final_usage}),
        json!({"type":"message_stop"}),
    ].iter().filter(|event| close_block || event["type"] != "content_block_stop")
    .map(|event| format!("data: {event}\n\n")).collect::<String>().into_bytes()
}

fn gemini_sse(part: Value) -> Vec<u8> {
    let event = serde_json::json!({
        "candidates":[{"content":{"parts":[part]},"finishReason":"STOP"}]
    });
    format!("data: {event}\n\n").into_bytes()
}

fn sse(text: &str) -> Vec<u8> {
    format!("data: {}\r\n\r\ndata: {{\"choices\":[{{\"index\":0,\"delta\":{{}},\"finish_reason\":\"stop\"}}]}}\n\ndata: [DONE]\n\n",serde_json::json!({"choices":[{"index":0,"delta":{"content":text}}]})).into_bytes()
}
#[tokio::test]
async fn meter_tracks_original_invocation_across_trailers_and_loss() {
    use aw::{
        metering::{Currency, Meter, Outcome as Dispatch},
        provider::{LazyHttpProvider, Provider},
    };
    use aw_agent_core::{
        AccountDescriptor, InvocationContext, Message, PrincipalId, ProviderAccounts, Role,
    };
    use std::sync::Arc;
    let trailer = r#"{"model":"routed","provider":"upstream","choices":[],"usage":{"prompt_tokens":10,"completion_tokens":4,"prompt_tokens_details":{"cached_tokens":3},"completion_tokens_details":{"reasoning_tokens":2},"cost":1.0001e-8,"cost_details":{"upstream_inference_cost":99}}}"#;
    let (tx, rx) = std::sync::mpsc::channel();
    let (starts, started) = std::sync::mpsc::channel();
    let meter = Meter::new("work", move |report| tx.send(report).unwrap())
        .unwrap()
        .before_send(|send| {
            send.model == "alias" && send.context.is_some_and(|ctx| ctx.ordinal <= 3)
        })
        .on_started(move |send| starts.send(send.id).unwrap());
    let actor = PrincipalId::new("tester").unwrap();
    let pool = ProviderAccounts::new("local").unwrap();
    let messages = [Message::text(1, Role::User, "private prompt")];
    let mut attempts = Vec::new();
    for ordinal in 1..=3 {
        let mut body = format!(
            r#"data: {{"choices":[{{"delta":{{"content":"answer"}},"finish_reason":"stop"}}]}}

data: {trailer}

"#
        )
        .into_bytes();
        if ordinal == 2 {
            // A later trailer contradicts the three cache hits out of ten prompt tokens.
            body.extend_from_slice(b"data: {\"choices\":[],\"usage\":{\"prompt_cache_miss_tokens\":8}}\n\ndata: [DONE]\n\n");
        } else if ordinal == 3 {
            // The last HTTP chunk carries both the usage separator and this line.
            body.extend_from_slice(b"\xff\n");
        }
        let (base, request) = fixture(200, "text/event-stream", body).await;
        let mut p = config::Profile::for_endpoint(config::ProviderKind::Openai, base);
        p.dialect = Some(config::Dialect::Openrouter);
        let provider = Arc::new(
            LazyHttpProvider::new(p, Duration::from_secs(3))
                .unwrap()
                .with_meter(meter.clone()),
        );
        if ordinal == 1 {
            pool.register(
                AccountDescriptor::personal("work", actor.clone(), "local", ["alias".to_owned()]),
                provider.clone(),
            )
            .unwrap();
        }
        let selection = pool.select(&actor, "work", "alias").unwrap();
        let context = InvocationContext {
            identity: selection.identity().clone(),
            turn_id: 7,
            ordinal,
            purpose: Default::default(),
            scope: None,
        };
        if ordinal == 1 {
            let denied = InvocationContext {
                ordinal: 4,
                ..context.clone()
            };
            let result = provider
                .invoke(
                    ModelCall::bound(&denied, &messages, &[], &Default::default()),
                    &mut ModelOutput::new(&mut |_| Ok(())),
                )
                .await;
            assert!(matches!(result, Err(aw::Error::Denied(_))));
            assert!(started.try_recv().is_err() && rx.try_recv().is_err());
        }
        let result = provider
            .invoke(
                ModelCall::bound(&context, &messages, &[], &Default::default()),
                &mut ModelOutput::new(&mut |_| Ok(())),
            )
            .await;
        assert_eq!(result.is_ok(), ordinal == 2);
        if ordinal == 3 {
            assert!(matches!(
                result,
                Err(aw::Error::Protocol("invalid UTF-8 in response"))
            ));
        }
        request.await.unwrap();
        let report = rx.try_recv().unwrap();
        assert_eq!(started.try_recv().unwrap(), report.id);
        assert!(started.try_recv().is_err() && rx.try_recv().is_err());
        assert_eq!(report.context.as_ref().unwrap().ordinal, ordinal);
        assert_eq!(
            &report.context.as_ref().unwrap().identity,
            selection.identity()
        );
        assert_eq!(report.requested_model, "alias");
        let totals = &report.observation.usage.totals;
        assert_eq!(totals.input_tokens, Some(10));
        assert_eq!(totals.output_tokens, Some(4));
        assert_eq!(report.observation.reported_model.as_deref(), Some("routed"));
        assert_eq!(report.observation.provider.as_deref(), Some("upstream"));
        assert_eq!(report.observation.usage.cache_read, Some(3));
        assert_eq!(report.observation.usage.reasoning, Some(2));
        assert_eq!(report.observation.invalid_usage, ordinal == 2);
        if ordinal == 2 {
            let estimate = report.estimate();
            assert!(estimate
                .gaps
                .contains(&aw::metering::Gap::InconsistentCounters));
            assert!(estimate.lines.is_empty());
        }
        let charge = report.observation.reported_charge.unwrap();
        assert_eq!(
            (charge.currency, charge.pico),
            (Currency::OpenRouterCredits, 10001)
        );
        assert!(!serde_json::to_string(&report)
            .unwrap()
            .contains("private prompt"));
        attempts.push(report);
    }
    let corrupt = attempts.pop().unwrap();
    assert_eq!(corrupt.outcome, Dispatch::Unconfirmed);
    let mut second = attempts.pop().unwrap();
    let first = attempts.pop().unwrap();
    assert!(first.destination.is_some());
    assert_ne!(first.destination, second.destination);
    assert_eq!(first.outcome, Dispatch::Unconfirmed);
    assert_eq!(second.outcome, Dispatch::Terminal);
    let charge = first.observation.reported_charge.unwrap();
    assert!(second.record_charge(first.id, charge).is_err());
    second.record_charge(second.id, charge).unwrap();
}

#[cfg(feature = "prompt-media")]
#[tokio::test]
async fn openrouter_inline_media_uses_the_selected_codec_and_keeps_usage_gaps() -> aw::Result<()> {
    use aw::{
        catalog::{Cache, ModelInfo, ModelOrigin, RateUnit::*},
        metering::{Gap, Meter},
    };
    use aw_agent_core::{Agent, AgentOptions, PromptMedia, PromptPart, TurnOptions};
    use base64::{engine::general_purpose::STANDARD, Engine};
    use serde_json::json;
    use std::sync::Arc;

    let video = include_bytes!("../examples/sdk-client/fixtures/pixel.webm");
    let url = format!("data:video/webm;base64,{}", STANDARD.encode(video));
    // One silent PCM sample.
    let wav = "UklGRiYAAABXQVZFZm10IBAAAAABAAEAgD4AAAB9AAACABAAZGF0YQIAAAAAAA==";
    let options = TurnOptions {
        parts: vec![
            PromptPart::Media(PromptMedia::from_bytes(video.to_vec()).unwrap()),
            PromptPart::Media(PromptMedia::from_bytes(STANDARD.decode(wav).unwrap()).unwrap()),
        ],
        ..Default::default()
    };
    // One silent Opus clip: same container as the video, different tracks.
    let silence = include_bytes!("../examples/sdk-client/fixtures/silence.webm");
    let audio = PromptMedia::from_bytes(silence.to_vec()).unwrap();
    assert_eq!(audio.mime_type(), "audio/webm");
    let chat = json!({"choices":[{"delta":{"content":"ok"},"finish_reason":"stop"}],
        "usage":{"prompt_tokens":7,"completion_tokens":2}});
    for (kind, reply, key, clip) in [
        (
            config::ProviderKind::Openai,
            (
                200,
                "text/event-stream",
                format!("data: {chat}\n\ndata: [DONE]\n\n").into_bytes(),
            ),
            "messages",
            json!({"type":"video_url","video_url":{"url":url}}),
        ),
        (
            config::ProviderKind::OpenaiResponses,
            compaction::answer("ok"),
            "input",
            json!({"type":"input_video","video_url":url}),
        ),
    ] {
        let (base, request) = fixture(reply.0, reply.1, reply.2).await;
        let mut profile = config::Profile::for_endpoint(kind, base);
        assert!(profile.validate_model_options("writer", &options).is_err());
        profile.dialect = Some(config::Dialect::Openrouter);
        let mut options = options.clone();
        let mut expected = vec![
            clip,
            json!({"type":"input_audio","input_audio":{"format":"wav","data":wav}}),
        ];
        let mut with_webm = options.clone();
        with_webm.parts.push(PromptPart::Media(audio.clone()));
        if key == "messages" {
            options = with_webm;
            expected.push(json!({"type":"input_audio","input_audio":{
                "format":"webm","data":STANDARD.encode(silence)
            }}));
        } else {
            assert!(profile
                .validate_model_options("writer", &with_webm)
                .is_err());
        }
        profile
            .model_capabilities
            .entry("no-video".into())
            .or_default()
            .video_input = Some(false);
        assert!(profile
            .validate_model_options("no-video", &options)
            .is_err());

        let dir = test_support::temp_dir("router-media");
        let cache = Cache::at(&dir);
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
        let mut info = ModelInfo::configured("writer".into());
        info.origin = ModelOrigin::ProviderDiscovery;
        let select = |info| -> aw::Result<_> {
            cache.store(&profile, vec![info], now)?;
            Ok(options.clone().with_generation(cache.admit_request(
                &profile,
                "writer",
                Default::default(),
            )?))
        };
        info.facets.input_modalities = Some(vec!["text".into(), "video".into()]);
        let blocked = select(info.clone())?;
        assert!(matches!(
            profile.validate_model_options("writer", &blocked),
            Err(aw::Error::Unavailable(_))
        ));
        info.facets
            .input_modalities
            .as_mut()
            .unwrap()
            .push("audio".into());
        let admitted = select(info)?;
        std::fs::remove_dir_all(dir)?;

        let (tx, rx) = std::sync::mpsc::channel();
        let http = HttpProvider::new(profile, Duration::from_secs(3))?
            .with_meter(Meter::new("work", move |report| tx.send(report).unwrap())?);
        let mut agent = Agent::builder()
            .model(Arc::new(http), AgentOptions::new("work", "writer"))
            .build()?;
        let turn = agent.generate(admitted.generate("")).await?.into_record();
        assert_eq!(turn.answer, "ok", "{:?}", turn.error);
        let (_, body) = request.await.unwrap();
        assert_eq!(
            body[key].as_array().unwrap().last().unwrap()["content"],
            Value::Array(expected)
        );
        let report = rx.try_recv().unwrap();
        let public = serde_json::to_string(&(&turn, &report)).unwrap();
        assert!(!public.contains(wav) && !public.contains(&url));
        assert!(!public.contains(&STANDARD.encode(silence)));
        let usage = &report.observation.usage;
        assert!(usage.sent_audio && usage.sent_video);
        let quote = micro_quote("writer", &[InputToken, OutputToken]);
        let price = quote.tariff.estimate(usage, None);
        for unit in [VideoInputToken, AudioInputToken] {
            assert!(price.gaps.contains(&Gap::MissingDetail(unit)));
        }
        assert!(!price.lines.contains_key(&InputToken));
    }
    Ok(())
}

#[cfg(feature = "prompt-media")]
#[tokio::test]
async fn missing_video_usage_cannot_be_priced_as_text() -> aw::Result<()> {
    use aw::{
        catalog::RateUnit::*,
        metering::{Charge, Currency, Gap, Meter},
    };
    use aw_agent_core::{Agent, AgentOptions, PromptMedia, PromptPart, TurnOptions};
    use std::sync::Arc;

    let event = serde_json::json!({
        "candidates":[{"content":{"role":"model","parts":[{"text":"ok"}]},"finishReason":"STOP"}],
        "usageMetadata":{"promptTokenCount":7,"candidatesTokenCount":2}
    });
    let response = |total| {
        let count = serde_json::json!({"usageMetadata":{"totalTokenCount":total}});
        let trailer =
            serde_json::json!({"candidates":[], "usageMetadata":{"thoughtsTokenCount":3}});
        let body = format!("data: {event}\n\ndata: {count}\n\ndata: {trailer}\n\n");
        (200, "text/event-stream", body.into_bytes())
    };
    // The first total anticipates the thoughts; the second contradicts them.
    let (base, requests) = script(vec![response(12), response(9)]).await;
    let mut requests = requests.into_iter();
    let (tx, rx) = std::sync::mpsc::channel();
    let http = HttpProvider::new_with_credential(
        config::Profile::for_endpoint(config::ProviderKind::Gemini, base),
        zeroize::Zeroizing::new("fixture".into()),
        Duration::from_secs(3),
    )?
    .with_meter(Meter::new("work", move |report| tx.send(report).unwrap())?);
    let mut agent = Agent::builder()
        .model(Arc::new(http), AgentOptions::new("work", "fixture"))
        .build()?;
    #[cfg(feature = "web")]
    agent.set_session_executor(Some(Arc::new(aw::session_process::SessionProcess::new(
        env!("CARGO_BIN_EXE_aw").into(),
        false,
    )?)));
    let video = include_bytes!("../examples/sdk-client/fixtures/pixel.webm");
    let options = TurnOptions {
        parts: vec![PromptPart::Media(
            PromptMedia::from_bytes(video.to_vec()).unwrap(),
        )],
        ..Default::default()
    };
    let turn = agent
        .generate(options.generate("Describe"))
        .await?
        .into_record();
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    let (_, body) = requests.next().unwrap().await.unwrap();
    assert_eq!(
        body["contents"][0]["parts"][1]["inlineData"]["mimeType"],
        "video/webm"
    );
    let observed = rx.try_recv().unwrap().observation;
    let turn = agent.prompt("Again").await?.into_record();
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    assert_eq!(turn.answer, "ok");
    requests.next().unwrap().await.unwrap();
    let mut report = rx.try_recv().unwrap();
    assert_eq!(
        (observed.invalid_usage, report.observation.invalid_usage),
        (false, true)
    );

    let usage = observed.usage;
    assert_eq!(usage.totals.input_tokens, Some(7));
    assert_eq!(usage.totals.output_tokens, Some(5));
    assert_eq!(usage.reasoning, Some(3));
    assert_eq!(usage.video_input, None);

    let estimate = micro_quote("fixture", &[InputToken, OutputToken])
        .tariff
        .estimate(&usage, None);
    assert_eq!(estimate.total_pico_usd(), None);
    assert!(estimate.gaps.contains(&Gap::MissingDetail(VideoInputToken)));
    assert!(estimate.gaps.contains(&Gap::MissingRate(ReasoningToken)));
    assert_eq!(estimate.lines[&OutputToken].quantity, 2);
    assert!(!estimate.lines.contains_key(&InputToken));
    assert_eq!(estimate.subtotal_pico_usd, Some(2_000_000));

    let charge = Charge::parse(Currency::Usd, "0.00001")?;
    report.record_charge(report.id, charge)?;
    let estimate = report.estimate();
    assert!(estimate.gaps.contains(&Gap::InconsistentCounters));
    assert!(estimate.lines.is_empty());
    assert_eq!(report.observation.reported_charge, Some(charge));
    Ok(())
}

fn micro_quote(model: &str, units: &[aw::catalog::RateUnit]) -> aw::metering::Quote {
    use aw::catalog::{PriceOrigin, ReportedRate, ReportedTariff};
    let mut tariff = ReportedTariff::default();
    for &unit in units {
        tariff
            .per_unit
            .insert(unit, ReportedRate::Usd("0.000001".into()));
    }
    aw::metering::Quote {
        model: model.into(),
        origin: PriceOrigin::UserOverride,
        observed_at: None,
        tariff,
    }
}

#[tokio::test]
async fn gemini_thoughts_without_a_count_leave_candidate_tokens_priced() -> aw::Result<()> {
    use aw::{catalog::RateUnit::*, metering::Gap};
    use serde_json::json;

    async fn receive(
        text: &str,
        candidates: u64,
        thoughts: Option<u64>,
        total: Option<u64>,
    ) -> aw::Result<aw::metering::Attempt> {
        let event = json!({"candidates":[{"content":{"parts":[
            {"thought":true,"text":text}, {"text":"ok","thoughtSignature":"fixture"}
        ]},"finishReason":"STOP"}]});
        let mut usage = json!({"promptTokenCount":7,"candidatesTokenCount":candidates});
        if let Some(n) = thoughts {
            usage["thoughtsTokenCount"] = json!(n);
        }
        if let Some(n) = total {
            usage["totalTokenCount"] = json!(n);
        }
        let trailer = json!({"usageMetadata":usage});
        let body = format!("data: {event}\n\ndata: {trailer}\n\n");
        let (base, request) = fixture(200, "text/event-stream", body.into_bytes()).await;
        let (mut agent, rx) = metered_echo_agent(config::ProviderKind::Gemini, base)?;
        let turn = agent.prompt("hello").await?.into_record();
        assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
        assert_eq!(turn.answer, "ok");
        request.await.unwrap();

        let report = rx.try_recv().unwrap();
        assert_eq!(report.observation.usage.reasoning, thoughts);
        assert_eq!(report.observation.usage.totals, turn.meta.unwrap().usage);
        assert_eq!(
            report.observation.usage.totals.output_tokens,
            Some(candidates + thoughts.unwrap_or(0))
        );
        let encoded = serde_json::to_string(&report).unwrap();
        assert!(!encoded.contains("synthetic-thought") && !encoded.contains("saw_reasoning"));
        Ok(report)
    }

    let private = "synthetic-thought";
    let plain = micro_quote("writer", &[InputToken, OutputToken]);
    let rated = micro_quote("writer", &[InputToken, OutputToken, ReasoningToken]);
    for (candidates, total) in [(2, None), (2, Some(12)), (0, Some(7))] {
        let mut report = receive(private, candidates, None, total).await?;
        for quote in [&plain, &rated] {
            report.quote = Some(quote.clone());
            let estimate = report.estimate();
            assert_eq!(estimate.total_pico_usd(), None);
            assert_eq!(estimate.gaps, [Gap::MissingDetail(ReasoningToken)].into());
            assert_eq!(estimate.lines[&OutputToken].quantity, candidates);
            assert_eq!(
                estimate.subtotal_pico_usd,
                Some((7 + candidates) * 1_000_000)
            );
        }
    }
    assert!(
        receive(private, 2, None, Some(8))
            .await?
            .observation
            .invalid_usage
    );
    let mut empty = receive("", 2, None, None).await?;
    empty.quote = Some(plain);
    assert_eq!(empty.estimate().estimated_micro_usd(), Some(9));
    for n in [0, 3] {
        let mut report = receive(private, 2, Some(n), Some(9 + n)).await?;
        report.quote = Some(rated.clone());
        assert_eq!(report.estimate().estimated_micro_usd(), Some(9 + n));
    }
    Ok(())
}

#[tokio::test]
async fn gemini_overflow_trailer_blocks_stale_estimates() -> aw::Result<()> {
    use aw::{
        catalog::RateUnit::*,
        metering::{Gap, Meter, Outcome as Dispatch},
        provider::Provider,
    };
    use aw_agent_core::{Message, Role};
    use serde_json::json;

    let event = json!({
        "candidates":[{"content":{"parts":[{"text":"ok"}]},"finishReason":"STOP"}],
        "usageMetadata":{"promptTokenCount":7,"candidatesTokenCount":2}
    });
    // The trailer fits alone; adding the two earlier candidate tokens overflows.
    let thoughts = u64::MAX - 1;
    let trailer = json!({"usageMetadata":{"promptTokenCount":1,"cachedContentTokenCount":1,
        "thoughtsTokenCount":thoughts}});
    let body = format!("data: {event}\n\ndata: {trailer}\n\n");
    let (base, request) = fixture(200, "text/event-stream", body.into_bytes()).await;
    let (tx, rx) = std::sync::mpsc::channel();
    let http = HttpProvider::new_with_credential(
        config::Profile::for_endpoint(config::ProviderKind::Gemini, base),
        zeroize::Zeroizing::new("fixture".into()),
        Duration::from_secs(3),
    )?
    .with_meter(Meter::new("work", move |report| tx.send(report).unwrap())?);
    let messages = [Message::text(1, Role::User, "hello")];
    let mut answer = String::new();
    let result = http
        .invoke(
            ModelCall::direct("fixture", &messages, &[]),
            &mut ModelOutput::new(&mut |part| {
                answer.push_str(part);
                Ok(())
            }),
        )
        .await;
    assert!(matches!(
        result,
        Err(aw::Error::Limit("reported token usage overflow"))
    ));
    assert_eq!(answer, "ok");
    request.await.unwrap();

    let mut report = rx.try_recv().unwrap();
    assert!(rx.try_recv().is_err());
    assert_eq!(report.outcome, Dispatch::Unconfirmed);
    report.quote = Some(micro_quote(
        "fixture",
        &[InputToken, OutputToken, CacheReadToken],
    ));
    let estimate = report.estimate();
    assert_eq!(estimate.subtotal_pico_usd, None, "{:?}", estimate.gaps);
    assert_eq!(
        estimate.gaps,
        [Gap::UnconfirmedStream, Gap::InconsistentCounters].into()
    );
    assert!(estimate.lines.is_empty());
    assert!(report.observation.invalid_usage);
    let usage = &report.observation.usage;
    assert_eq!(usage.totals.input_tokens, Some(1));
    assert_eq!(usage.totals.output_tokens, None);
    assert_eq!(usage.cache_read, Some(1));
    assert_eq!(usage.reasoning, Some(thoughts));
    Ok(())
}

async fn metered_messages(start: Value, delta: Value) -> aw::Result<aw::metering::Attempt> {
    use aw::{
        metering::{Meter, Outcome as Dispatch},
        provider::Provider,
    };
    use aw_agent_core::{Message, Role};

    let body = messages_sse_with_usage(
        serde_json::json!({"type":"text","text":"ok"}),
        "end_turn",
        start,
        delta,
        true,
    );
    let (base, request) = fixture(200, "text/event-stream", body).await;
    let profile = config::Profile::for_endpoint(config::ProviderKind::Anthropic, base);
    let (tx, rx) = std::sync::mpsc::channel();
    let http = HttpProvider::new(profile, Duration::from_secs(3))?
        .with_meter(Meter::new("work", move |report| tx.send(report).unwrap())?);
    let messages = [Message::text(1, Role::User, "hello")];
    let mut answer = String::new();
    let meta = http
        .invoke(
            ModelCall::direct("writer", &messages, &[]),
            &mut ModelOutput::new(&mut |part| {
                answer.push_str(part);
                Ok(())
            }),
        )
        .await?
        .meta();
    assert!(meta.complete());
    assert_eq!(answer, "ok");
    assert!(request.await.unwrap().0.starts_with("POST /messages "));
    let report = rx.try_recv().unwrap();
    assert_eq!(report.outcome, Dispatch::Terminal);
    assert_eq!(report.observation.usage.totals, meta.usage);
    Ok(report)
}

#[tokio::test]
async fn messages_write_correction_preserves_initial_cache_overflow() -> aw::Result<()> {
    use aw::{catalog::RateUnit::*, metering::Gap};
    use serde_json::json;

    for (writes, total) in [(u64::MAX - 1, Some(4_000_000)), (u64::MAX, None)] {
        let mut report = metered_messages(
            json!({"cache_read_input_tokens":1,"cache_creation_input_tokens":writes}),
            json!({"cache_creation_input_tokens":0,"input_tokens":2,"output_tokens":1}),
        )
        .await?;
        let usage = &report.observation.usage;
        assert_eq!(usage.totals.input_tokens, Some(3));
        assert_eq!(usage.totals.output_tokens, Some(1));
        assert_eq!((usage.cache_read, usage.cache_write), (Some(1), Some(0)));

        report.quote = Some(micro_quote(
            "writer",
            &[InputToken, OutputToken, CacheReadToken, CacheWriteToken],
        ));
        let estimate = report.estimate();
        assert_eq!(estimate.total_pico_usd(), total, "initial writes: {writes}");
        assert_eq!(report.observation.invalid_usage, total.is_none());
        if total.is_none() {
            assert_eq!(estimate.gaps, [Gap::InconsistentCounters].into());
            assert_eq!(estimate.subtotal_pico_usd, None);
            assert!(estimate.lines.is_empty());
        }
    }
    Ok(())
}

#[tokio::test]
async fn messages_validate_search_counts_and_their_container() -> aw::Result<()> {
    use aw::{catalog::RateUnit::*, metering::Gap};
    use serde_json::json;

    let three = json!({"web_search_requests":3});
    let zero = json!({"web_search_requests":0});
    let malformed = json!([three]);
    for (first, last, searches, total) in [
        (&three, &Value::Null, 3, Some(12_000_000)),
        (&three, &zero, 0, Some(9_000_000)),
        (&zero, &malformed, 0, None),
        (&malformed, &zero, 0, None),
    ] {
        let mut report = metered_messages(
            json!({"input_tokens":7,"server_tool_use":first}),
            json!({"output_tokens":2,"server_tool_use":last}),
        )
        .await?;
        let usage = &report.observation.usage;
        assert_eq!(usage.totals.input_tokens, Some(7));
        assert_eq!(usage.totals.output_tokens, Some(2));
        assert_eq!(usage.web_searches, Some(searches));
        report.quote = Some(micro_quote("writer", &[InputToken, OutputToken, WebSearch]));
        let estimate = report.estimate();
        assert_eq!(estimate.total_pico_usd(), total, "{first} then {last}");
        if total.is_none() {
            assert_eq!(estimate.gaps, [Gap::InconsistentCounters].into());
            assert_eq!(estimate.subtotal_pico_usd, None);
            assert!(estimate.lines.is_empty());
        }
    }
    Ok(())
}

#[tokio::test]
async fn messages_ttl_without_write_total_keeps_independent_lines() -> aw::Result<()> {
    use aw::{catalog::RateUnit::*, metering::Gap};
    use serde_json::json;

    let usage = json!({"input_tokens":1,"cache_read_input_tokens":3,
        "cache_creation":{"ephemeral_1h_input_tokens":4}});
    let mut report = metered_messages(usage, json!({"output_tokens":2})).await?;
    assert!(!report.observation.invalid_usage);
    assert_eq!(report.observation.usage.totals.input_tokens, None);
    assert_eq!(report.observation.usage.cache_write, None);

    report.quote = Some(micro_quote(
        "writer",
        &[InputToken, OutputToken, CacheReadToken, CacheWriteToken1h],
    ));
    let estimate = report.estimate();
    assert_eq!(
        estimate.gaps,
        [Gap::MissingInput, Gap::MissingDetail(CacheWriteToken)].into()
    );
    assert!(!estimate.lines.contains_key(&InputToken));
    assert!(!estimate.lines.contains_key(&CacheWriteToken));
    assert_eq!(estimate.lines[&CacheWriteToken1h].quantity, 4);
    assert_eq!(estimate.lines[&CacheReadToken].quantity, 3);
    assert_eq!(estimate.lines[&OutputToken].quantity, 2);
    assert_eq!(estimate.subtotal_pico_usd, Some(9_000_000));
    assert_eq!(estimate.total_pico_usd(), None);
    Ok(())
}

#[tokio::test]
async fn responses_preserve_split_usage_at_completion() -> aw::Result<()> {
    use aw::{
        metering::{Gap, Meter, Outcome as Dispatch},
        provider::Provider,
    };
    use aw_agent_core::{Message, Role};
    use serde_json::json;

    let delta = json!({"type":"response.output_text.delta","delta":"ok"});
    let done = json!({"type":"response.completed","response":{
        "status":"completed","usage":{"output_tokens":2},
        "output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"ok"}]}]
    }});
    let totals = [8, 9];
    let responses = totals.map(|total| {
        let progress = json!({"type":"response.in_progress","response":{
            "status":"in_progress","usage":{"input_tokens":7,"total_tokens":total}
        }});
        let body = format!("data: {progress}\n\ndata: {delta}\n\ndata: {done}\n\n");
        (200, "text/event-stream", body.into_bytes())
    });
    let (base, requests) = script(responses.into()).await;
    let profile = config::Profile::for_endpoint(config::ProviderKind::OpenaiResponses, base);
    let (tx, rx) = std::sync::mpsc::channel();
    let http = HttpProvider::new(profile, Duration::from_secs(3))?
        .with_meter(Meter::new("work", move |report| tx.send(report).unwrap())?);
    let messages = [Message::text(1, Role::User, "hello")];
    for (total, request) in totals.into_iter().zip(requests) {
        let mut answer = String::new();
        let meta = http
            .invoke(
                ModelCall::direct("m", &messages, &[]),
                &mut ModelOutput::new(&mut |part| {
                    answer.push_str(part);
                    Ok(())
                }),
            )
            .await?
            .meta();
        let (headers, _) = request.await.unwrap();
        assert!(headers.starts_with("POST /responses "));
        assert!(meta.complete());
        assert_eq!(answer, "ok");
        assert_eq!(meta.usage.input_tokens, Some(7));
        assert_eq!(meta.usage.output_tokens, Some(2));
        let report = rx.try_recv().unwrap();
        assert!(rx.try_recv().is_err());
        assert_eq!(report.outcome, Dispatch::Terminal);
        assert_eq!(report.observation.usage.totals, meta.usage);
        assert_eq!(report.observation.invalid_usage, total == 8);
        assert_eq!(
            report.estimate().gaps.contains(&Gap::InconsistentCounters),
            total == 8
        );
    }
    Ok(())
}

#[tokio::test]
async fn chat_audio_correction_cannot_erase_a_cache_split_overrun() -> aw::Result<()> {
    use aw::{
        catalog::RateUnit::*,
        metering::{Gap, Outcome as Dispatch},
    };
    use serde_json::json;

    let trailer = json!({"choices":[],"usage":{
        "prompt_tokens":3,"completion_tokens":2,"total_tokens":5,
        "prompt_tokens_details":{"audio_tokens":0}
    }});
    for (audio, expected) in [(3, Some(5)), (4, None)] {
        let first = json!({
            "choices":[{"delta":{"content":"ok"},"finish_reason":"stop"}],
            "usage":{"prompt_cache_hit_tokens":3,"prompt_cache_miss_tokens":0,
                "prompt_tokens_details":{"audio_tokens":audio}}
        });
        let body = format!("data: {first}\n\ndata: {trailer}\n\ndata: [DONE]\n\n");
        let (base, request) = fixture(200, "text/event-stream", body.into_bytes()).await;
        let (mut agent, rx) = metered_echo_agent(config::ProviderKind::Openai, base)?;
        let turn = agent.prompt("hello").await?.into_record();
        assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
        assert_eq!(turn.answer, "ok");
        request.await.unwrap();

        let mut report = rx.try_recv().unwrap();
        assert_eq!(report.outcome, Dispatch::Terminal);
        let usage = &report.observation.usage;
        assert_eq!(usage.totals, turn.meta.unwrap().usage);
        assert_eq!(usage.totals.input_tokens, Some(3));
        assert_eq!(usage.totals.output_tokens, Some(2));
        assert_eq!((usage.cache_read, usage.cache_misses), (Some(3), Some(0)));
        assert_eq!(usage.audio_input, Some(0));

        report.quote = Some(micro_quote(
            "writer",
            &[InputToken, OutputToken, CacheReadToken],
        ));
        let estimate = report.estimate();
        assert_eq!(
            estimate.estimated_micro_usd(),
            expected,
            "initial audio: {audio}"
        );
        assert_eq!(report.observation.invalid_usage, expected.is_none());
        if expected.is_none() {
            assert_eq!(estimate.gaps, [Gap::InconsistentCounters].into());
            assert_eq!(estimate.subtotal_pico_usd, None);
        }
    }
    Ok(())
}

#[tokio::test]
async fn chat_reasoning_needs_a_count_before_pricing_output() -> aw::Result<()> {
    use aw::{
        catalog::RateUnit::*,
        metering::{Gap, Meter},
        provider::Provider,
    };
    use aw_agent_core::{Message, Role};
    use serde_json::json;

    let private = Some("private-chain");
    let answer = json!({"choices":[{"delta":{"content":"ok"},"finish_reason":"stop"}]});
    let totals = json!({"choices":[],"usage":{"prompt_tokens":7,"completion_tokens":2}});
    let cases = [
        (None, Some(&[][..])),
        (Some(""), Some(&[])),
        (private, Some(&[1, 0])),
        (private, Some(&[0, 1])),
        (private, Some(&[])),
        (private, None),
    ];
    let responses = cases.map(|(reasoning, updates)| {
        let hidden = json!({"choices":[{"delta":{"reasoning_content":reasoning}}]});
        let mut body = format!("data: {hidden}\n\ndata: {answer}\n\n");
        if updates.is_some() {
            body.push_str(&format!("data: {totals}\n\n"));
        }
        for n in updates.unwrap_or_default() {
            let detail = json!({"choices":[],"usage":{
                "completion_tokens_details":{"reasoning_tokens":n}
            }});
            body.push_str(&format!("data: {detail}\n\n"));
        }
        body.push_str("data: [DONE]\n\n");
        (200, "text/event-stream", body.into_bytes())
    });
    let (base, requests) = script(responses.into()).await;
    let mut profile = config::Profile::for_endpoint(config::ProviderKind::Openai, base);
    profile.dialect = Some(config::Dialect::ReasoningContent);
    profile.reasoning_effort = Some(config::ReasoningEffort::High);
    let (tx, rx) = std::sync::mpsc::channel();
    let http = HttpProvider::new(profile, Duration::from_secs(3))?
        .with_meter(Meter::new("work", move |report| tx.send(report).unwrap())?);
    let messages = [Message::text(1, Role::User, "hello")];
    let quote = micro_quote("m", &[InputToken, OutputToken]);
    for ((reasoning, updates), request) in cases.into_iter().zip(requests) {
        let mut visible = String::new();
        let reply = http
            .invoke(
                ModelCall::direct("m", &messages, &[]),
                &mut ModelOutput::new(&mut |text| {
                    visible.push_str(text);
                    Ok(())
                }),
            )
            .await?;
        let (_, body) = request.await.unwrap();
        assert_eq!(body["reasoning_effort"], "high");
        assert_eq!(visible, "ok");
        assert!(reply.provider_context.is_none());
        let mut report = rx.try_recv().unwrap();
        let encoded = serde_json::to_string(&report).unwrap();
        assert!(!encoded.contains("private-chain") && !encoded.contains("saw_reasoning"));
        report.quote = Some(quote.clone());
        let estimate = report.estimate();
        let Some(updates) = updates else {
            assert_eq!(
                estimate.gaps,
                [Gap::MissingInput, Gap::MissingOutput].into()
            );
            continue;
        };
        assert_eq!(estimate.lines[&InputToken].quantity, 7);
        let count = updates.last().copied();
        assert_eq!(report.observation.usage.totals.output_tokens, Some(2));
        assert_eq!(report.observation.usage.reasoning, count);
        match count {
            None if reasoning == private => {
                assert_eq!(estimate.gaps, [Gap::MissingDetail(ReasoningToken)].into());
                assert_eq!(estimate.lines.len(), 1);
                assert_eq!(estimate.subtotal_pico_usd, Some(7_000_000));
                assert_eq!(estimate.total_pico_usd(), None);
            }
            None | Some(0) => assert_eq!(estimate.estimated_micro_usd(), Some(9)),
            Some(n) => {
                assert_eq!(estimate.gaps, [Gap::MissingRate(ReasoningToken)].into());
                assert_eq!(estimate.lines[&ReasoningToken].quantity, n);
                assert_eq!(estimate.lines[&OutputToken].quantity, 2 - n);
                assert_eq!(estimate.subtotal_pico_usd, Some(8_000_000));
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn chat_error_keeps_reasoning_evidence_without_releasing_the_delta() -> aw::Result<()> {
    use aw::{
        catalog::RateUnit::*,
        metering::{Gap, Outcome as Dispatch},
    };
    use serde_json::json;

    let private = "hidden-reasoning";
    for (earlier, index, current, count, subtotal) in [
        ("", 0, "", None, 9),
        ("", 0, private, Some(0), 9),
        ("", 1, private, None, 9),
        (private, 0, "", None, 7),
        ("", 0, private, None, 7),
    ] {
        let first = json!({"choices":[{"delta":{"reasoning_content":earlier}}]});
        let error = json!({
            "error":{"message":"hidden-error"},
            "usage":{"prompt_tokens":7,"completion_tokens":2,
                "completion_tokens_details":{"reasoning_tokens":count}},
            "choices":[{"index":index,"delta":{"content":"hidden-answer","reasoning_content":current,
                "tool_calls":[{"index":0,"id":"a","function":{"name":"echo","arguments":"{}"}}]},
                "finish_reason":"tool_calls"}]
        });
        let body = format!("data: {first}\n\ndata: {error}\n\ndata: [DONE]\n\n");
        let (base, request) = fixture(200, "text/event-stream", body.into_bytes()).await;
        let (mut agent, rx) = metered_echo_agent(config::ProviderKind::Openai, base)?;
        let turn = agent.prompt("hello").await?.into_record();
        request.await.unwrap();
        assert_eq!(turn.outcome, Outcome::Failed);
        assert!(turn.answer.is_empty() && turn.tool_records.is_empty());
        assert_eq!(turn.invocations.len(), 1);

        let mut report = rx.try_recv().unwrap();
        assert!(rx.try_recv().is_err());
        assert_eq!(report.outcome, Dispatch::Unconfirmed);
        let encoded = serde_json::to_string(&(&turn, &report)).unwrap();
        assert!(!encoded.contains("hidden-") && !encoded.contains("saw_reasoning"));
        let usage = &report.observation.usage;
        assert_eq!(usage.totals.input_tokens, Some(7));
        assert_eq!(usage.totals.output_tokens, Some(2));
        assert_eq!(usage.reasoning, count);

        report.quote = Some(micro_quote("writer", &[InputToken, OutputToken]));
        let estimate = report.estimate();
        assert_eq!(estimate.total_pico_usd(), None);
        assert_eq!(
            estimate.subtotal_pico_usd,
            Some(subtotal * 1_000_000),
            "{estimate:?}"
        );
        assert_eq!(estimate.lines[&InputToken].quantity, 7);
        if subtotal == 7 {
            assert_eq!(estimate.lines.len(), 1);
            assert_eq!(
                estimate.gaps,
                [Gap::MissingDetail(ReasoningToken), Gap::UnconfirmedStream].into()
            );
        } else {
            assert_eq!(estimate.lines[&OutputToken].quantity, 2);
            assert_eq!(estimate.gaps, [Gap::UnconfirmedStream].into());
        }
    }
    Ok(())
}

#[cfg(all(target_os = "linux", feature = "web"))]
#[tokio::test]
async fn agent_reuses_session_worker_and_survives_its_death_without_replay() {
    use aw_client::{Client, Command, Receipt, Snapshot};
    use aw_platform::pid_identity::{self, ProcessSignal};
    use std::{
        fs,
        os::{
            fd::{AsFd, OwnedFd},
            unix::fs::MetadataExt,
        },
        path::{Path, PathBuf},
        process::{self, Child, Stdio},
    };

    fn owns_root(path: &Path, held: &fs::File) -> bool {
        let (Ok(now), Ok(original)) = (path.symlink_metadata(), held.metadata()) else {
            return false;
        };
        path.is_absolute()
            && path.canonicalize().is_ok_and(|p| p == path)
            && now.is_dir()
            && now.mode() & 0o077 == 0
            && Some(now.uid()) == aw_platform::effective_uid()
            && (now.dev(), now.ino()) == (original.dev(), original.ino())
    }

    struct Owner {
        child: Child,
        root: PathBuf,
        held: fs::File,
    }
    impl Drop for Owner {
        fn drop(&mut self) {
            let _ = self.child.kill();
            if self.child.wait().is_ok() && owns_root(&self.root, &self.held) {
                let _ = fs::remove_dir_all(&self.root);
            }
        }
    }

    fn require_parent(pid: u32, parent: u32) {
        let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
        let expected = format!("PPid:\t{parent}");
        assert!(status.lines().any(|line| line == expected));
    }

    fn session_worker(owner: &Child) -> (u32, OwnedFd) {
        let parent = owner.id();
        require_parent(parent, process::id());
        let executable = fs::read_link(format!("/proc/{parent}/exe")).unwrap();
        let mut worker = None;
        for task in fs::read_dir(format!("/proc/{parent}/task")).unwrap() {
            let children = fs::read_to_string(task.unwrap().path().join("children")).unwrap();
            for pid in children.split_whitespace() {
                let pid = pid.parse::<u32>().unwrap();
                // Pin before inspecting the child. Only the original pidfd can be signalled.
                let fd = pid_identity::open(pid).unwrap();
                let cmd = fs::read(format!("/proc/{pid}/cmdline")).unwrap();
                let mut args = cmd.split(|&b| b == 0).skip(1);
                if args.next() != Some(b"__aw-session-worker-v1".as_slice()) {
                    continue;
                }
                assert!(args.eq([b"".as_slice()]));
                require_parent(pid, parent);
                assert_eq!(
                    fs::read_link(format!("/proc/{pid}/exe")).unwrap(),
                    executable
                );
                assert_eq!(pid_identity::live_pid(fd.as_fd()).unwrap(), pid);
                assert!(worker.replace((pid, fd)).is_none(), "multiple workers");
            }
        }
        worker.expect("missing aw session worker")
    }

    async fn dispatch(
        client: &mut Client,
        view: &Snapshot,
        provider: &TcpListener,
        text: &str,
    ) -> (u64, TcpStream) {
        let input = view.prepare(text.into(), text.into(), None).unwrap();
        let receipt: Receipt = client.call(Command::Prompt(input)).await.unwrap();
        let (stream, _, body) = accept_request(provider).await.unwrap();
        let last = body["messages"].as_array().unwrap().last().unwrap();
        assert_eq!(last["content"], text);
        (receipt.run_id, stream)
    }

    let provider = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = std::env::temp_dir();
    assert!(base.is_absolute());
    assert_eq!(base.canonicalize().unwrap(), base);
    assert!(!base.starts_with(env!("CARGO_MANIFEST_DIR")));
    if let Some(home) = std::env::var_os("HOME") {
        assert!(!base.starts_with(home));
    }
    let root = test_support::temp_dir("worker");
    assert_eq!(root.parent(), Some(base.as_path()));
    let held = fs::File::open(&root).unwrap();
    assert!(owns_root(&root, &held));
    let socket = root.join("s");
    let child = process::Command::new(env!("CARGO_BIN_EXE_aw"))
        .env_clear()
        .env("HOME", &root)
        .env("TMPDIR", &root)
        .current_dir(&root)
        .stdin(Stdio::null())
        .args(["agent", "--server-socket"])
        .arg(&socket)
        .arg("--state-dir")
        .arg(root.join("state"))
        .args(["--tools-mode", "off", "--provider-profile", "llama"])
        .args(["--model-id", "fixture", "--provider-base-url"])
        .arg(format!("http://{}/v1", provider.local_addr().unwrap()))
        .spawn()
        .unwrap();
    let mut owner = Owner { child, root, held };
    tokio::time::timeout(Duration::from_secs(25), async {
        let uid = aw_client::local::effective_uid().unwrap();
        while aw_client::local::socket_identity(&socket, uid).is_err() {
            assert!(owner.child.try_wait().unwrap().is_none(), "aw agent exited");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let mut client = Client::connect(&socket).await.unwrap();
        let start = client.snapshot().await.unwrap();
        let (first, stream) = dispatch(&mut client, &start, &provider, "first").await;
        let (_, worker) = session_worker(&owner.child);
        reply(stream, 200, "text/event-stream", &sse("ready")).await;
        client.follow(first, |_| Ok(())).await.unwrap();
        let ready = client.snapshot().await.unwrap();
        assert_eq!(ready.turns[0]["outcome"], "completed");
        assert_eq!(ready.turns[0]["answer"], "ready");

        let (second, paused) = dispatch(&mut client, &ready, &provider, "second").await;
        let (pid, _) = session_worker(&owner.child);
        assert_eq!(pid_identity::live_pid(worker.as_fd()).unwrap(), pid);
        pid_identity::signal(worker.as_fd(), ProcessSignal::Kill).unwrap();

        // No provider response or EOF: worker loss alone must settle the Turn.
        let view = tokio::select! {
            biased;
            _ = provider.accept() => panic!("provider request replayed after worker death"),
            view = async {
                client.follow(second, |_| Ok(())).await.unwrap();
                Client::connect(&socket).await.unwrap().snapshot().await.unwrap()
            } => view,
        };
        drop(paused);
        assert_eq!(view.instance, start.instance);
        assert!(!view.is_busy());
        assert_eq!(view.turns.len(), 2, "{:?}", view.last_error);
        assert_eq!(view.turns[0], ready.turns[0]);
        assert_eq!(view.turns[1]["prompt"], "second");
        let outcome = view.turns[1]["outcome"].as_str();
        assert!(
            matches!(outcome, Some("failed" | "cancelled")),
            "{outcome:?}"
        );
        assert!(owner.child.try_wait().unwrap().is_none());
    })
    .await
    .expect("aw agent did not settle the session worker regression in time");
}

#[tokio::test]
async fn openai_stream_and_request_shape() {
    let (base, request) = fixture(200, "text/event-stream", sse("héllo 🐦")).await;
    let mut p = config::builtins().remove("llama").unwrap();
    p.base_url = format!("{base}/v1");
    let provider = HttpProvider::new(p, Duration::from_secs(2)).unwrap();
    let mut c = Conversation::new("system".into()).unwrap();
    let mut seen = String::new();
    let t = c
        .send(
            &provider,
            "fixture",
            "model",
            "question".into(),
            Duration::from_secs(5),
            1024,
            pending(),
            |s| {
                seen.push_str(s);
                Ok(())
            },
        )
        .await
        .unwrap();
    assert_eq!(t.outcome, Outcome::Completed);
    assert_eq!(seen, "héllo 🐦");
    let (_, sent) = request.await.unwrap();
    assert_eq!(sent["stream"], true);
    assert_eq!(sent["messages"][0]["role"], "system");
    assert_eq!(sent["messages"][1]["content"], "question");
    assert!(sent.get("tools").is_none());
    assert!(sent["messages"][0].get("id").is_none());
}

#[tokio::test]
async fn private_input_origin_does_not_change_the_chat_request() -> aw::Result<()> {
    use aw_agent_core::{
        input_history::{Origin, Source, View},
        Agent, AgentOptions, Generate,
    };
    use std::sync::Arc;

    let (base, requests) = script(vec![(200, "text/event-stream", sse("ok")); 2]).await;
    let mut profile = config::builtins().remove("llama").unwrap();
    profile.base_url = format!("{base}/v1");
    let provider = Arc::new(HttpProvider::new(profile, Duration::from_secs(2))?);
    for origin in [Origin::Human, Origin::Automation] {
        let mut agent = Agent::builder()
            .model(provider.clone(), AgentOptions::new("fixture", "model"))
            .build()?;
        let selected = agent.default_selection()?;
        let turn = agent
            .generate_from(
                Source::new(origin),
                Generate::text("continue").using(&selected),
            )
            .await?
            .into_record();
        assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
        assert_eq!(
            agent
                .input_history()
                .recall(agent.turns(), View::Origin(origin), 1),
            ["continue"]
        );
    }

    let [human, automation]: [Request; 2] = requests.try_into().unwrap();
    let (_, human) = human.await.unwrap();
    assert_eq!(human, automation.await.unwrap().1);
    assert_eq!(
        human["messages"],
        serde_json::json!([{"role":"user","content":"continue"}])
    );
    Ok(())
}

#[tokio::test]
async fn azure_uses_deployment_path_and_only_api_key_header() {
    use aw::provider::Provider;
    let (base, request) = fixture(200, "text/event-stream", sse("answer")).await;
    let mut profile = config::builtins().remove("ollama").unwrap();
    profile
        .apply_api_overrides(Some(config::ProviderKind::Azure), Some(&base), None)
        .unwrap();
    for invalid in ["..", "a/b", "x?api-version=y", "%2F"] {
        assert!(profile.inference_endpoint(invalid).is_err());
    }
    profile.token_field = config::TokenField::MaxCompletionTokens;
    let deployment = profile.policy.models.entry("deploy-1".into()).or_default();
    deployment.constraints.max_tokens = Some(128);
    assert_eq!(profile.resolve_model("deploy-2").unwrap().max_tokens, None);
    let provider = HttpProvider::new_with_credential(
        profile,
        "fixture-only".to_owned().into(),
        Duration::from_secs(2),
    )
    .unwrap();
    let messages = [aw::conversation::Message::text(
        1,
        aw_agent_core::Role::User,
        "hello",
    )];
    let mut answer = String::new();
    provider
        .invoke(
            ModelCall::direct("deploy-1", &messages, &[]),
            &mut ModelOutput::new(&mut |t| {
                answer.push_str(t);
                Ok(())
            }),
        )
        .await
        .unwrap();
    assert_eq!(answer, "answer");
    let (headers, body) = request.await.unwrap();
    assert!(headers.starts_with(
        "POST /openai/deployments/deploy-1/chat/completions?api-version=2024-10-21 HTTP/1.1"
    ));
    assert!(headers.contains("\r\napi-key: fixture-only"));
    assert!(!headers.contains("authorization:"));
    assert!(!body.to_string().contains("fixture-only"));
    assert_eq!(body["model"], "deploy-1");
    assert_eq!(body["max_completion_tokens"], 128);
    assert!(body.get("max_tokens").is_none());
}

#[tokio::test]
async fn named_runtime_instances_keep_same_model_and_credentials_separate() {
    use aw::provider::Provider;
    let ollama = |answer: &str| {
        serde_json::json!({"message":{"content":answer},"done":true,"done_reason":"stop"})
            .to_string()
            .into_bytes()
    };
    let (first, left) = fixture(200, "application/x-ndjson", ollama("left")).await;
    let (second, right) = fixture(200, "application/x-ndjson", ollama("right")).await;
    let mut config = config::FileConfig::default();
    for (name, url) in [("desk", first), ("lab", second)] {
        let mut p = config.connection("ollama").unwrap();
        p.apply_api_overrides(None, Some(&url), None).unwrap();
        p.model = Some("shared-alias".into());
        config.add_connection(name, p).unwrap();
    }
    assert!(config
        .add_connection("desk", config.connection("lab").unwrap())
        .is_err());
    let connections = config.connections();
    assert_eq!(
        connections["ollama-cloud"].api_key_env.as_deref(),
        Some("OLLAMA_API_KEY")
    );
    assert_ne!(
        config::destination_fingerprint(&connections["desk"]).unwrap(),
        config::destination_fingerprint(&connections["lab"]).unwrap()
    );
    let send = |name: &'static str, key: &'static str| {
        let p = config.connection(name).unwrap();
        async move {
            let model = p.model.clone().unwrap();
            let provider =
                HttpProvider::new_with_credential(p, key.to_owned().into(), Duration::from_secs(2))
                    .unwrap();
            let mut answer = String::new();
            provider
                .invoke(
                    ModelCall::direct(
                        &model,
                        &[aw::conversation::Message::text(
                            1,
                            aw_agent_core::Role::User,
                            "hello",
                        )],
                        &[],
                    ),
                    &mut ModelOutput::new(&mut |t| {
                        answer.push_str(t);
                        Ok(())
                    }),
                )
                .await
                .unwrap();
            answer
        }
    };
    let (a, b) = tokio::join!(send("desk", "desk-key"), send("lab", "lab-key"));
    assert_eq!((a.as_str(), b.as_str()), ("left", "right"));
    for (rx, key) in [(left, "desk-key"), (right, "lab-key")] {
        let (headers, body) = rx.await.unwrap();
        assert!(headers.starts_with("POST /api/chat "));
        assert!(headers.contains(&format!("authorization: Bearer {key}\r\n")));
        assert_eq!(body["model"], "shared-alias");
    }
}

#[tokio::test]
async fn model_constraints_follow_the_selected_connection_without_granting_models() {
    use aw::provider::{LazyHttpProvider, Provider};
    use aw_agent_core::{AccountDescriptor, Message, PrincipalId, ProviderAccounts, Role};
    use std::sync::Arc;

    let (base, request) = fixture(200, "text/event-stream", sse("ok")).await;
    let mut config = config::parse(
        &format!(
            r#"
        [profiles.work]
        kind="openai"
        base_url="{base}/v1"
        model="writer"
        models=["reader"]
        [model_policy.organization.all.defaults]
        max_tokens=512
        constraints.max_tokens=768
        overrides.max_tokens=["user","session"]
        [profiles.work.policy.defaults]
        max_tokens=1024
        [profiles.work.capabilities]
        tools=true
        context_tokens=32000
        video_input=true
        [profiles.work.model_capabilities.reader]
        tools=false
        thinking=false
        context_tokens=16000
        [profiles.work.model_capabilities.unlisted]
        tools=true
    "#
        ),
        None,
    )
    .unwrap();
    let work = config.connection("work").unwrap();
    let mut other = work.clone();
    other.model_capabilities.clear();
    config.add_connection("other", other).unwrap();
    let roundtrip: config::FileConfig =
        serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let accounts = ProviderAccounts::new("local").unwrap();
    for name in ["work", "other"] {
        let profile = roundtrip.connection(name).unwrap();
        accounts
            .register(
                AccountDescriptor::personal(
                    name,
                    actor.clone(),
                    "local",
                    profile.effective_models(),
                ),
                Arc::new(LazyHttpProvider::new(profile, Duration::from_secs(1)).unwrap()),
            )
            .unwrap();
    }
    let reader = accounts.select(&actor, "work", "reader").unwrap();
    assert!(!reader.supports_tools().unwrap());
    let facts = reader.recorded_inference().unwrap().unwrap();
    assert_eq!(facts.context_tokens, Some(16000));
    assert_eq!(
        facts.supports_video_input,
        Some(false),
        "no Chat video encoder"
    );
    assert!(accounts
        .select(&actor, "work", "writer")
        .unwrap()
        .supports_tools()
        .unwrap());
    assert!(accounts
        .select(&actor, "other", "reader")
        .unwrap()
        .supports_tools()
        .unwrap());
    assert!(accounts.select(&actor, "work", "unlisted").is_err());
    let session: config::ModelPolicy = serde_json::from_value(serde_json::json!({
        "models": {"writer":{"max_tokens":128,"reasoning_effort":"high"}}
    }))
    .unwrap();
    let mut too_large = session.clone();
    too_large.models.get_mut("writer").unwrap().max_tokens = Some(769);
    assert!(work.with_session_policy(Some(too_large)).is_err());
    let mut profile = work.with_session_policy(Some(session)).unwrap();
    assert_eq!(work.resolve_model("writer").unwrap().max_tokens, Some(512));
    profile.reasoning_effort = Some(config::ReasoningEffort::High);
    let provider = LazyHttpProvider::new(profile, Duration::from_secs(1)).unwrap();
    let messages = [Message::text(1, Role::User, "question")];
    assert!(provider
        .invoke(
            ModelCall::direct("reader", &messages, &[]),
            &mut ModelOutput::new(&mut |_| Ok(()))
        )
        .await
        .is_err());
    provider
        .invoke(
            ModelCall::direct("writer", &messages, &[]),
            &mut ModelOutput::new(&mut |_| Ok(())),
        )
        .await
        .unwrap();
    let (_, body) = request.await.unwrap();
    assert_eq!(body["model"], "writer");
    assert_eq!(body["max_tokens"], 128);
    assert_eq!(body["reasoning_effort"], "high");
}

#[cfg(feature = "structured-output")]
#[tokio::test]
async fn snapshot_checks_controls_and_the_later_strict_schema() -> aw::Result<()> {
    use aw::catalog::{Cache, ModelInfo, ModelOrigin};
    use aw_agent_core::{Agent, AgentOptions, OutputSchema, TurnOptions};
    use std::sync::Arc;

    let (base, requests) = script(vec![
        compaction::answer(r#"{"value":1}"#),
        compaction::answer(r#"{"value":2}"#),
        compaction::answer("next"),
    ])
    .await;
    let mut requests = requests.into_iter();
    let mut profile = config::Profile::for_endpoint(config::ProviderKind::OpenaiResponses, base);
    profile.dialect = Some(config::Dialect::Openrouter);
    profile.max_tokens = Some(128);
    let responses = |verbosity| config::GenerationOptions::Responses { verbosity };
    profile.options = Some(responses(config::Verbosity::Medium));
    let high = responses(config::Verbosity::High);
    profile.model_options.insert("writer".into(), high);
    profile.policy.defaults.overrides.insert(
        config::ModelField::Options,
        [config::OverrideScope::Request].into(),
    );
    profile
        .policy
        .models
        .entry("reader".into())
        .or_default()
        .overrides
        .insert(config::ModelField::Options, Default::default());
    let dir = test_support::temp_dir("schema-snapshot");
    let cache = Cache::at(&dir);
    let mut model = ModelInfo::configured("writer".into());
    model.origin = ModelOrigin::ProviderDiscovery;
    model.facets.reasoning = Some(aw::catalog::ReasoningInfo {
        default_enabled: Some(true),
        supported_efforts: Some(vec![Some("none".into()), Some("high".into())]),
        ..Default::default()
    });
    let select = |parameters: &[&str], request| {
        let mut info = model.clone();
        info.facets.supported_parameters = Some(parameters.iter().map(|s| s.to_string()).collect());
        let mut reader = info.clone();
        reader.id = "reader".into();
        cache.store(
            &profile,
            vec![info, reader],
            std::time::UNIX_EPOCH.elapsed().unwrap().as_secs(),
        )?;
        cache.admit_request(&profile, "writer", request)
    };
    // Check inherited controls as well as explicit overrides, including zero.
    assert!(matches!(
        select(&["verbosity"], config::RequestOptions::default()),
        Err(aw::Error::Unavailable("selected model rejects max_tokens"))
    ));
    let request = config::RequestOptions {
        temperature: Some(0.0),
        reasoning_effort: Some(config::ReasoningEffort::Instant),
        options: Some(responses(config::Verbosity::Low)),
        ..Default::default()
    };
    assert!(matches!(
        select(&["max_tokens", "verbosity"], request.clone()),
        Err(aw::Error::Unavailable("selected model rejects temperature"))
    ));
    assert!(matches!(
        select(&["max_tokens", "temperature"], request.clone()),
        Err(aw::Error::Unavailable("selected model rejects verbosity"))
    ));

    let mut params = vec!["max_tokens", "temperature", "verbosity", "response_format"];
    let explicit = config::RequestOptions {
        schema_protocol: Some(config::Protocol::Responses),
        ..Default::default()
    };
    assert!(matches!(
        select(&params, explicit.clone()),
        Err(aw::Error::Unavailable(
            "selected model rejects strict schemas"
        ))
    ));
    let prior = select(&params, request.clone())?;
    params.push("structured_outputs");
    let current = select(&params, request.clone())?;
    assert_eq!(
        current.contract().options,
        Some(responses(config::Verbosity::Low))
    );
    assert_eq!(
        current.contract().option_source,
        config::OptionSource::Request
    );
    let reader = cache.admit_request(&profile, "reader", Default::default())?;
    assert_eq!(
        reader.contract().options,
        Some(responses(config::Verbosity::Medium))
    );
    assert_eq!(
        reader.contract().option_source,
        config::OptionSource::Connection
    );

    // The exact writer setting blocks this snapshot until reset. The
    // reset must leave sampling, effort, output cap and schema intact.
    let inherited = profile.resolve_request("writer", &explicit)?;
    assert_eq!(inherited.options, Some(high));
    assert_eq!(inherited.option_source, config::OptionSource::Model);
    assert!(matches!(
        select(
            &["max_tokens", "temperature", "structured_outputs"],
            explicit.clone()
        ),
        Err(aw::Error::Unavailable("selected model rejects verbosity"))
    ));
    let clear = config::RequestOptions {
        reset: [config::Reset::Options].into(),
        ..Default::default()
    };
    assert!(matches!(
        profile.resolve_request("reader", &clear),
        Err(aw::Error::Config(_))
    ));
    let reset = cache.admit_request(
        &profile,
        "writer",
        config::RequestOptions {
            temperature: request.temperature,
            reasoning_effort: request.reasoning_effort,
            schema_protocol: explicit.schema_protocol,
            ..clear
        },
    )?;
    assert_eq!(reset.contract().options, None);
    std::fs::remove_dir_all(dir)?;
    let mut options = TurnOptions::default().with_generation(prior);
    profile.validate_model_options("writer", &options)?;
    let schema = OutputSchema::from_slice(
        br#"{"type":"object","properties":{"value":{"type":"integer"}},"required":["value"],"additionalProperties":false}"#,
    )?;
    options.output_schema = Some(schema.clone());
    assert!(matches!(
        profile.validate_model_options("writer", &options),
        Err(aw::Error::Unavailable(
            "selected model rejects strict schemas"
        ))
    ));

    // Both models advertise strict schemas, but only writer permits request Options.
    assert!(matches!(
        profile.resolve_request("reader", &explicit),
        Err(aw::Error::Config(_))
    ));
    let mut reader = TurnOptions::default().with_generation(reader);
    profile.validate_model_options("reader", &reader)?;
    options.generation = None;
    profile.validate_model_options("writer", &options)?;
    reader.output_schema = Some(schema.clone());
    let checks = [
        profile.validate_model_options("reader", &options),
        profile.validate_model_options("reader", &reader),
    ];
    assert!(
        checks
            .iter()
            .all(|r| matches!(r, Err(aw::Error::Config(_)))),
        "{checks:?}"
    );

    let http = HttpProvider::new(profile, Duration::from_secs(3))?;
    let mut agent = Agent::builder()
        .model(Arc::new(http), AgentOptions::new("work", "writer"))
        .build()?;
    #[cfg(feature = "web")]
    agent.set_session_executor(Some(Arc::new(aw::session_process::SessionProcess::new(
        env!("CARGO_BIN_EXE_aw").into(),
        false,
    )?)));
    for generation in [current, reset] {
        options = options.with_generation(generation);
        let turn = agent.generate(options.generate("go")).await?.into_record();
        assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    }
    let (_, low) = requests.next().unwrap().await.unwrap();
    let (_, reset) = requests.next().unwrap().await.unwrap();
    for body in [&low, &reset] {
        assert_eq!(body["model"], "writer");
        assert_eq!(body["max_output_tokens"], 128);
        assert_eq!(body["temperature"], 0.0);
        assert_eq!(body["reasoning"], serde_json::json!({"effort":"none"}));
        assert_eq!(body["text"]["format"]["strict"], true);
        assert_eq!(&body["text"]["format"]["schema"], schema.schema());
    }
    assert_eq!(low["text"]["verbosity"], "low");
    assert!(reset["text"].get("verbosity").is_none());

    let turn = agent.prompt("next").await?.into_record();
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    let (_, body) = requests.next().unwrap().await.unwrap();
    assert_eq!(body["model"], "writer");
    assert_eq!(body["text"]["verbosity"], "high");
    assert!(body["text"].get("format").is_none());
    Ok(())
}

#[tokio::test]
async fn request_overrides_last_through_tools_but_not_the_next_turn() -> aw::Result<()> {
    use aw_agent_core::{Agent, AgentOptions, PrincipalId, ToolEffect, ToolPolicy, TurnOptions};
    use std::sync::Arc;
    let call = serde_json::json!({"choices":[{"index":0,"delta":{
        "reasoning_content":"private fixture",
        "tool_calls":[{"index":0,"id":"a","type":"function","function":{"name":"echo","arguments":"{}"}}]
    },"finish_reason":"tool_calls"}]});
    let (base, requests) = script(vec![
        (
            200,
            "text/event-stream",
            format!("data: {call}\n\ndata: [DONE]\n\n").into_bytes(),
        ),
        (200, "text/event-stream", sse("first")),
        (200, "text/event-stream", sse("second")),
    ])
    .await;
    let mut profile = config::Profile::for_endpoint(config::ProviderKind::Openai, base);
    profile.dialect = Some(config::Dialect::Deepseek);
    profile.policy.defaults.constraints.max_tokens = Some(512);
    let session = serde_json::from_str(
        r#"{"models":{"writer":{
        "max_tokens":256,"reasoning_effort":"instant","temperature":0.2}}}"#,
    )
    .unwrap();
    let profile = profile.with_session_policy(Some(session))?;
    let http = aw::provider::LazyHttpProvider::new(profile.clone(), Duration::from_secs(3))?;
    let mut policy = ToolPolicy::default();
    policy.permit_host(PrincipalId::new("local")?, "echo", &ToolEffect::Unknown)?;
    let mut agent = Agent::builder()
        .model(Arc::new(http), AgentOptions::new("work", "writer"))
        .tool_policy(policy)
        .tool(compaction::Echo)
        .build()?;
    let request = |max_tokens| config::RequestOptions {
        max_tokens: Some(max_tokens),
        reasoning_effort: Some(config::ReasoningEffort::High),
        reset: [config::Reset::Temperature].into(),
        ..Default::default()
    };
    assert!(agent
        .generate(
            TurnOptions::default()
                .with_generation(request(513))
                .generate("blocked")
        )
        .await
        .is_err());

    let dir = test_support::temp_dir("request");
    let cache = aw::catalog::Cache::at(&dir);
    let mut info = aw::catalog::ModelInfo::configured("writer".into());
    info.origin = aw::catalog::ModelOrigin::ProviderDiscovery;
    info.output_tokens = Some(400);
    info.supports_tools = Some(true);
    let reasoning = |effort: &str| aw::catalog::ReasoningInfo {
        supported_efforts: Some(vec![Some(effort.into())]),
        ..Default::default()
    };
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    info.facets.supported_parameters = Some(vec!["max_tokens".into(), "tools".into()]);
    cache.store(&profile, vec![info.clone()], now)?;
    assert!(cache
        .admit_request(&profile, "writer", request(400))
        .is_err());
    info.facets.reasoning = Some(reasoning("low"));
    cache.store(&profile, vec![info.clone()], now)?;
    assert!(cache
        .admit_request(&profile, "writer", request(400))
        .is_err());
    info.facets.reasoning = Some(reasoning("high"));
    cache.store(&profile, vec![info], now)?;
    assert!(cache
        .admit_request(&profile, "writer", request(401))
        .is_err());
    let admitted = cache.admit_request(&profile, "writer", request(400))?;
    assert_eq!(admitted.contract().capabilities.tools, Some(true));
    let options = TurnOptions::default().with_generation(admitted);
    std::fs::remove_dir_all(dir)?;

    // The key actually selected by the executor must match even on its first call.
    let other = HttpProvider::new_with_credential(
        profile,
        zeroize::Zeroizing::new("other".into()),
        Duration::from_secs(3),
    )?;
    let mut changed = Agent::builder()
        .model(Arc::new(other), AgentOptions::new("work", "writer"))
        .build()?;
    let blocked = changed
        .generate(options.generate("wrong account"))
        .await?
        .into_record();
    assert_eq!(blocked.outcome, Outcome::Failed);
    assert_eq!(
        blocked.error,
        Some(aw::Error::Denied("model snapshot credential changed").to_string())
    );
    let first = agent.generate(options.generate("go")).await?.into_record();
    assert_eq!(first.answer, "first");
    assert!(!serde_json::to_string(&first)
        .unwrap()
        .contains("private fixture"));
    // Live continuations were valid in the first Turn, not retained history.
    let next = agent.next_turn_id();
    let mut started = false;
    let replay = agent
        .generate(options.generate("again"))
        .on_event(|event| {
            started |= matches!(event, aw_agent_core::AgentEvent::Started { .. });
            Ok(())
        })
        .await;
    assert!(!started);
    assert!(matches!(replay, Err(aw::Error::Unavailable(_))));
    assert_eq!(agent.next_turn_id(), next);
    let second = agent.prompt("next").await?.into_record();
    assert_eq!(second.id, next);
    assert_eq!(second.answer, "second");
    for (i, request) in requests.into_iter().enumerate() {
        let (_, body) = request.await.unwrap();
        if i < 2 {
            assert_eq!(body["max_tokens"], 400);
            assert_eq!(body["reasoning_effort"], "high");
            assert!(body.get("temperature").is_none());
        } else {
            assert_eq!(body["max_tokens"], 256);
            assert_eq!(body["thinking"]["type"], "disabled");
            assert_eq!(body["temperature"], 0.2);
        }
        assert_eq!(body.to_string().contains("private fixture"), i == 1);
    }
    Ok(())
}

#[tokio::test]
async fn messages_manual_budget_respects_reset_limits_and_request_locks() -> aw::Result<()> {
    use aw::catalog::{Cache, ModelInfo, ModelOrigin};
    use aw::config::{
        GenerationOptions::Anthropic, ModelField, OverrideScope, RequestOptions, Reset,
    };
    use aw_agent_core::{Agent, AgentOptions, TurnOptions};
    use serde_json::json;
    use std::sync::Arc;

    let reply = messages_sse(json!({"type":"text","text":"ok"}), "end_turn");
    let (base, wires) = script(vec![(200, "text/event-stream", reply); 3]).await;
    let mut profile = config::Profile::for_endpoint(config::ProviderKind::Anthropic, base);
    let writer = profile.policy.models.entry("writer".into()).or_default();
    writer.max_tokens = Some(2048);
    writer.options = Some(Anthropic {
        budget_tokens: 1024,
    });
    writer
        .overrides
        .insert(ModelField::MaxTokens, [OverrideScope::Request].into());
    assert_eq!(profile.resolve_model("writer")?.max_tokens, Some(2048));

    let budget = |budget_tokens| RequestOptions {
        options: Some(Anthropic { budget_tokens }),
        ..Default::default()
    };
    let reset = |tokens| RequestOptions {
        reset: [Reset::MaxTokens].into(),
        ..budget(tokens)
    };
    for invalid in [budget(4095), reset(4096)] {
        assert!(matches!(
            profile.resolve_request("writer", &invalid),
            Err(aw::Error::Config(message)) if message == "Messages thinking requires 1024 or more tokens below max_tokens and no reasoning_effort"
        ));
    }

    let dir = test_support::temp_dir("messages-budget");
    let cache = Cache::at(&dir);
    let mut info = ModelInfo::configured("writer".into());
    info.origin = ModelOrigin::ProviderDiscovery;
    info.supports_thinking = Some(true);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    cache.store(&profile, vec![info.clone()], now)?;

    // A permissive snapshot cannot authorize replacing or clearing the budget.
    let clear = RequestOptions {
        reset: [Reset::Options].into(),
        ..Default::default()
    };
    for field in [ModelField::Options, ModelField::Reasoning] {
        let mut locked = profile.clone();
        locked
            .policy
            .defaults
            .overrides
            .insert(field, Default::default());
        cache.admit_request(&locked, "writer", Default::default())?;
        for request in [budget(1536), clear.clone()] {
            assert!(matches!(
                cache.admit_request(&locked, "writer", request),
                Err(aw::Error::Config(message)) if message == "Request cannot override Options under the active model policy"
            ));
        }
    }

    let accepted = cache.admit_request(&profile, "writer", reset(4095))?;
    assert_eq!(accepted.contract().max_tokens, Some(4096));
    info.supports_thinking = Some(false);
    cache.store(&profile, vec![info], now)?;
    assert!(matches!(
        cache.admit_request(&profile, "writer", Default::default()),
        Err(aw::Error::Unavailable(
            "active thinking unavailable on selected model"
        ))
    ));
    let cleared = cache.admit_request(
        &profile,
        "writer",
        RequestOptions {
            temperature: Some(0.5),
            ..clear
        },
    )?;
    assert_eq!(cleared.contract().options, None);
    std::fs::remove_dir_all(dir)?;

    let http = HttpProvider::new(profile, Duration::from_secs(2))?;
    let mut agent = Agent::builder()
        .model(Arc::new(http), AgentOptions::new("work", "writer"))
        .build()?;
    let cases = [
        (
            TurnOptions::default().with_generation(accepted),
            4096,
            Some(4095),
            None,
        ),
        (
            TurnOptions::default().with_generation(cleared),
            2048,
            None,
            Some(0.5),
        ),
        (TurnOptions::default(), 2048, Some(1024), None),
    ];
    for ((options, cap, budget, temperature), wire) in cases.into_iter().zip(wires) {
        let turn = agent.generate(options.generate("go")).await?.into_record();
        assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
        assert_eq!(turn.answer, "ok");
        let (headers, body) = wire.await.unwrap();
        assert!(headers.starts_with("POST /messages "));
        assert_eq!(body["model"], "writer");
        assert_eq!(body["max_tokens"], cap);
        let thinking = budget.map(|n| json!({"type":"enabled","budget_tokens":n}));
        assert_eq!(body.get("thinking"), thinking.as_ref());
        assert_eq!(
            body.get("temperature"),
            temperature.map(Value::from).as_ref()
        );
    }
    Ok(())
}

async fn chat_snapshot_body(
    provider: std::sync::Arc<HttpProvider>,
    model: &str,
    admitted: aw::catalog::AdmittedRequest,
    wire: Request,
) -> aw::Result<Value> {
    use aw_agent_core::{Agent, AgentOptions, Generate};

    let mut agent = Agent::builder()
        .model(provider, AgentOptions::new("work", model))
        .build()?;
    let turn = agent
        .generate(Generate::text("question").settings(admitted))
        .await?
        .into_record();
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    assert_eq!(turn.answer, "ok");
    let (headers, body) = wire.await.unwrap();
    assert!(headers.starts_with("POST /chat/completions "));
    assert_eq!(body["model"], model);
    assert!(body.get("reasoning_effort").is_none());
    Ok(body)
}

#[tokio::test]
async fn openrouter_personal_budget_is_inactive_only_on_the_capped_model() -> aw::Result<()> {
    use aw::catalog::{Cache, ModelInfo, ModelOrigin, ReasoningInfo};
    use aw::config::{
        GenerationOptions::Openrouter, ModelField, OptionSource, PolicySource, RouterReasoning,
    };
    use serde_json::json;
    use std::sync::Arc;

    let (base, wires) = script(vec![(200, "text/event-stream", sse("ok")); 2]).await;
    let mut profile = config::Profile::for_endpoint(config::ProviderKind::Openai, base);
    profile.dialect = Some(config::Dialect::Openrouter);
    let disabled = Openrouter {
        reasoning: RouterReasoning::Disabled,
    };
    let budget = |tokens| Openrouter {
        reasoning: RouterReasoning::MaxTokens(tokens),
    };
    profile.model_options.insert("writer".into(), disabled);
    let mut policies = config::ModelPolicies::default();
    let writer = policies
        .organization
        .all
        .models
        .entry("writer".into())
        .or_default();
    writer.constraints.max_tokens = Some(1024);
    policies.user.base.all.defaults.options = Some(budget(1024));
    let profile = policies.resolve(&Default::default(), "work", profile, None)?;

    // The ceiling supplies the output limit, not a max_tokens preference.
    let exact = profile.explain_model("writer")?;
    assert_eq!(exact.constraints.max_tokens, Some(1024));
    assert_eq!(exact.sources[&ModelField::Options], PolicySource::Provider);
    assert_eq!(exact.inactive, [(ModelField::Options, PolicySource::User)]);
    let other = profile.explain_model("writer-2")?;
    assert_eq!(other.constraints.max_tokens, None);
    assert_eq!(other.sources[&ModelField::Options], PolicySource::User);
    assert!(other.inactive.is_empty());
    for trace in [&exact, &other] {
        assert!(!trace.sources.contains_key(&ModelField::Reasoning));
        assert!(!trace.sources.contains_key(&ModelField::MaxTokens));
    }

    // Top-level output and nested reasoning budgets are independent controls.
    let mut writer = ModelInfo::configured("writer".into());
    writer.origin = ModelOrigin::ProviderDiscovery;
    writer.facets.supported_parameters = Some(vec!["max_tokens".into()]);
    writer.facets.reasoning = Some(ReasoningInfo {
        supported_efforts: Some(vec![Some("none".into())]),
        supports_max_tokens: Some(false),
        ..Default::default()
    });
    let mut sibling = ModelInfo::configured("writer-2".into());
    sibling.origin = ModelOrigin::ProviderDiscovery;
    sibling.facets.supported_parameters = Some(vec![]);
    sibling.facets.reasoning = Some(ReasoningInfo {
        supports_max_tokens: Some(true),
        ..Default::default()
    });

    let dir = test_support::temp_dir("openrouter-siblings");
    let cache = Cache::at(&dir);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    cache.store(&profile, vec![writer, sibling], now)?;
    let admit = |id: &str, request| cache.admit_request(&profile, id, request);
    let request = |tokens| config::RequestOptions {
        options: Some(budget(tokens)),
        ..Default::default()
    };
    assert!(matches!(
        admit("writer", request(1024)),
        Err(aw::Error::Config(message)) if message == "reasoning budget must be positive and below max_tokens"
    ));
    assert!(matches!(
        admit("writer", request(1023)),
        Err(aw::Error::Unavailable(
            "selected model rejects reasoning budgets"
        ))
    ));
    let output = config::RequestOptions {
        max_tokens: Some(1025),
        ..Default::default()
    };
    assert!(matches!(
        admit("writer-2", output),
        Err(aw::Error::Unavailable("selected model rejects max_tokens"))
    ));
    let capped = admit("writer", Default::default())?;
    let uncapped = admit("writer-2", Default::default())?;
    std::fs::remove_dir_all(dir)?;

    let http = Arc::new(HttpProvider::new(profile.clone(), Duration::from_secs(2))?);
    let cases = [
        (
            "writer",
            capped,
            Some(1024),
            disabled,
            OptionSource::Model,
            json!({"effort":"none"}),
        ),
        (
            "writer-2",
            uncapped,
            None,
            budget(1024),
            OptionSource::Connection,
            json!({"max_tokens":1024}),
        ),
    ];
    for ((model, admitted, cap, options, source, reasoning), wire) in cases.into_iter().zip(wires) {
        for contract in [profile.resolve_model(model)?, admitted.contract()] {
            assert_eq!(contract.max_tokens, cap);
            assert_eq!(contract.option_source, source);
            assert_eq!(contract.options, Some(options));
            assert_eq!(contract.thinking, Some(model == "writer-2"));
            assert_eq!(contract.reasoning_effort, None);
        }
        let body = chat_snapshot_body(http.clone(), model, admitted, wire).await?;
        assert_eq!(body["reasoning"], reasoning);
        assert_eq!(body.get("max_tokens"), cap.map(Value::from).as_ref());
        for key in [
            "max_completion_tokens",
            "max_output_tokens",
            "effort",
            "thinking",
            "think",
        ] {
            assert!(body.get(key).is_none(), "unexpected {key} for {model}");
        }
    }
    Ok(())
}

#[tokio::test]
async fn portable_chat_dialects_select_native_options_without_carrying_trust() {
    use aw::provider::Provider;
    use aw_agent_core::{Message, Role};
    let (base, request) = fixture(200, "text/event-stream", sse("answer")).await;
    let mut profile = config::Preset::named("deepseek").unwrap().profile();
    profile.ca_file = Some("old-private-ca.pem".into());
    profile.allow_insecure_http = true;
    profile
        .apply_api_overrides(None, Some(&base), None)
        .unwrap();
    assert!(
        profile.api_key_env.is_none() && profile.ca_file.is_none() && !profile.allow_insecure_http
    );
    let settings = config::parse(
        &format!(
            r#"
        [profiles.proxy]
        kind = "openai"
        base_url = "{base}"
        dialect = "deepseek"
        [profiles.proxy.options]
        type = "deepseek"
        thinking = false
        [profiles.proxy.model_options."same"]
        type = "deepseek"
        thinking = true
        effort = "max"
    "#
        ),
        None,
    )
    .unwrap();
    let mut proxy = settings.connection("proxy").unwrap();
    assert_eq!(profile.adapter(), proxy.adapter());
    let messages = [Message::text(1, Role::User, "hello")];
    let normal = config::Profile::for_endpoint(config::ProviderKind::Openai, &base);
    let standard = HttpProvider::new(normal, Duration::from_secs(2)).unwrap();
    assert!(standard.body(&messages, "same").get("thinking").is_none());
    proxy.temperature = Some(0.3);
    assert!(proxy.validate().is_err());
    proxy.temperature = None;
    let provider = HttpProvider::new(proxy, Duration::from_secs(2)).unwrap();
    let other = provider.body(&messages, "other");
    assert_eq!(other["thinking"]["type"], "disabled");
    assert!(other.get("reasoning_effort").is_none());
    provider
        .invoke(
            ModelCall::direct("same", &messages, &[]),
            &mut ModelOutput::new(&mut |_| Ok(())),
        )
        .await
        .unwrap();
    let (headers, body) = request.await.unwrap();
    assert!(!headers.contains("authorization:"));
    assert_eq!(body["thinking"]["type"], "enabled");
    assert_eq!(body["reasoning_effort"], "max");
    assert!(body.get("temperature").is_none());
}

#[tokio::test]
async fn deepseek_switches_respect_explicitly_empty_snapshot_controls() -> aw::Result<()> {
    use aw::catalog::{Cache, ModelInfo, ModelOrigin};
    use aw::config::{GenerationOptions, ReasoningEffort, RequestOptions};
    use std::sync::Arc;

    let (base, wires) = script(vec![(200, "text/event-stream", sse("ok")); 3]).await;
    let mut profile = config::Profile::for_endpoint(config::ProviderKind::Openai, base);
    profile.dialect = Some(config::Dialect::Deepseek);
    let dir = test_support::temp_dir("deepseek-switch");
    let cache = Cache::at(&dir);
    let mut info = ModelInfo::configured("writer".into());
    info.origin = ModelOrigin::ProviderDiscovery;
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    let switch = |thinking| RequestOptions {
        options: Some(GenerationOptions::Deepseek {
            thinking,
            effort: None,
        }),
        ..Default::default()
    };
    let instant = RequestOptions {
        reasoning_effort: Some(ReasoningEffort::Instant),
        ..Default::default()
    };
    let admit = |request| cache.admit_request(&profile, "writer", request);
    info.facets.supported_parameters = Some(vec![]);
    cache.store(&profile, vec![info.clone()], now)?;
    let omitted = admit(RequestOptions::default())?;
    let denied = [switch(true), switch(false), instant.clone()].map(|r| admit(r).map(|_| ()));
    assert!(
        denied.iter().all(|r| matches!(
            r,
            Err(aw::Error::Unavailable(
                "selected model rejects reasoning control"
            ))
        )),
        "{denied:?}"
    );

    info.facets.supported_parameters = None;
    cache.store(&profile, vec![info.clone()], now)?;
    let enabled = admit(switch(true))?;
    info.facets.supported_parameters = Some(vec!["reasoning".into()]);
    info.supports_thinking = Some(false);
    cache.store(&profile, vec![info], now)?;
    // Omission assumes on; Instant is an actual off switch.
    assert_eq!(profile.resolve_model("writer")?.thinking, Some(true));
    for request in [RequestOptions::default(), switch(true)] {
        assert!(matches!(
            admit(request),
            Err(aw::Error::Unavailable(
                "active thinking unavailable on selected model"
            ))
        ));
    }
    assert_eq!(
        profile.resolve_request("writer", &instant)?.options,
        switch(false).options
    );
    let disabled = admit(instant)?;
    assert_eq!(disabled.contract().capabilities.thinking, Some(false));
    std::fs::remove_dir_all(dir)?;

    let http = Arc::new(HttpProvider::new(profile, Duration::from_secs(2))?);
    for ((admitted, active, expected), wire) in [
        (omitted, true, None),
        (enabled, true, Some("enabled")),
        (disabled, false, Some("disabled")),
    ]
    .into_iter()
    .zip(wires)
    {
        assert_eq!(admitted.contract().thinking, Some(active));
        let body = chat_snapshot_body(http.clone(), "writer", admitted, wire).await?;
        let expected = expected.map(|kind| serde_json::json!({"type":kind}));
        assert_eq!(body.get("thinking"), expected.as_ref());
        assert!(body.get("reasoning").is_none());
    }
    Ok(())
}

#[tokio::test]
async fn chat_listener_moves_select_kind_specific_model_caps_and_wire_controls() -> aw::Result<()> {
    use aw::config::ProviderKind;
    use aw::provider::Provider;
    use aw_agent_core::{Message, Role};

    let file = config::parse(
        r#"
        [profiles.work]
        kind = "openai"
        base_url = "http://127.0.0.1:1/v1"
        dialect = "deepseek"
        token_field = "max_completion_tokens"
        include_usage = false
        reasoning_effort = "instant"
        policy.models.writer.constraints.max_tokens = 32
        [model_policy.organization.kinds]
        openai.models.writer.constraints.max_tokens = 128
        openai-text.models.writer.constraints.max_tokens = 256
        "#,
        None,
    )?;
    let original = file.connection("work").unwrap();
    assert_eq!(original.resolve_model("writer")?.max_tokens, Some(32));
    let messages = [Message::text(1, Role::User, "hello")];

    for (kind, cap) in [(ProviderKind::Openai, 128), (ProviderKind::OpenaiText, 256)] {
        let (base, wire) = fixture(200, "text/event-stream", sse("ok")).await;
        let mut moved = original.clone();
        moved.apply_api_overrides(Some(kind), Some(&base), None)?;
        assert_eq!(moved.resolve_model("writer-2")?.max_tokens, None);
        let contract = moved.validate_generation("writer", &messages, &[])?;
        assert_eq!(contract.max_tokens, Some(cap));
        assert_eq!(contract.thinking, Some(false));
        assert_eq!(contract.reasoning_effort, None);
        let over = config::RequestOptions {
            max_tokens: Some(cap + 1),
            ..Default::default()
        };
        assert!(matches!(
            moved.resolve_request("writer", &over),
            Err(aw::Error::Config(_))
        ));

        let http = HttpProvider::new(moved, Duration::from_secs(2))?;
        http.invoke(
            ModelCall::direct("writer", &messages, &[]),
            &mut ModelOutput::new(&mut |_| Ok(())),
        )
        .await?;
        let (_, body) = wire.await.unwrap();
        assert_eq!(body["model"], "writer");
        assert!(body.get("reasoning_effort").is_none());
        if kind == ProviderKind::Openai {
            assert_eq!(body["max_completion_tokens"], cap);
            assert!(body.get("max_tokens").is_none());
            assert!(body.get("stream_options").is_none());
            assert!(body.get("temperature").is_none());
            assert_eq!(body["thinking"]["type"], "disabled");
        } else {
            assert_eq!(body["max_tokens"], cap);
            assert!(body.get("max_completion_tokens").is_none());
            assert_eq!(body["stream_options"]["include_usage"], true);
            assert_eq!(body["temperature"], 0);
            assert!(body.get("thinking").is_none());
        }
    }
    Ok(())
}

#[tokio::test]
async fn text_runtime_contract_survives_a_different_listener() -> aw::Result<()> {
    use aw::catalog::{Cache, ModelInfo, ModelOrigin};
    use aw_agent_core::{Agent, AgentOptions, TurnOptions};
    use std::sync::Arc;

    let (base, request) = fixture(200, "text/event-stream", sse("local answer")).await;
    let mut p = config::Preset::named("zerogravity").unwrap().profile();
    p.apply_api_overrides(None, Some(&format!("{base}/v1")), None)?;
    assert!(!p.supports_tools());
    assert!(
        config::Profile::for_endpoint(config::ProviderKind::Openai, &p.base_url).supports_tools()
    );
    p.reasoning_effort = Some(config::ReasoningEffort::High);
    assert!(p.validate().is_err());
    p.reasoning_effort = Some(config::ReasoningEffort::Instant);

    let dir = test_support::temp_dir("text-runtime");
    let cache = Cache::at(&dir);
    let mut info = ModelInfo::configured("local".into());
    info.origin = ModelOrigin::ProviderDiscovery;
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    info.facets.supported_parameters = Some(vec![]);
    cache.store(&p, vec![info.clone()], now)?;
    assert!(matches!(
        cache.admit_request(&p, "local", Default::default()),
        Err(aw::Error::Unavailable("selected model rejects temperature"))
    ));
    info.facets.supported_parameters = Some(vec!["temperature".into()]);
    cache.store(&p, vec![info], now)?;
    let admitted = cache.admit_request(&p, "local", Default::default())?;
    std::fs::remove_dir_all(dir)?;
    assert_eq!(admitted.contract().reasoning_effort, p.reasoning_effort);
    assert_eq!(admitted.contract().thinking, Some(false));

    let http = HttpProvider::new(p, Duration::from_secs(2))?;
    let mut agent = Agent::builder()
        .model(Arc::new(http), AgentOptions::new("work", "local"))
        .build()?;
    let options = TurnOptions::default().with_generation(admitted);
    let turn = agent
        .generate(options.generate("question"))
        .await?
        .into_record();
    assert_eq!(turn.answer, "local answer");
    let (headers, body) = request.await.unwrap();
    assert!(headers.starts_with("POST /v1/chat/completions "));
    assert!(!headers.contains("authorization:"));
    assert!(body.get("tools").is_none() && body.get("reasoning_effort").is_none());
    assert_eq!(body["temperature"], 0);
    assert_eq!(body["stream_options"]["include_usage"], true);
    Ok(())
}

const FLASH_LITE: &str = "gemini-2.5-flash-lite";

async fn gemini_fixture() -> aw::Result<(config::Profile, Request)> {
    let (profile, mut wires) = gemini_script(1).await?;
    Ok((profile, wires.pop().unwrap()))
}

async fn gemini_script(count: usize) -> aw::Result<(config::Profile, Vec<Request>)> {
    let answer = gemini_sse(serde_json::json!({"text":"ok"}));
    let (base, wires) = script(vec![(200, "text/event-stream", answer); count]).await;
    let mut profile = config::Profile::for_endpoint(config::ProviderKind::Gemini, base);
    let mut key = config::StoredKey::fresh()?;
    key.bind("work", |_, _| Ok("fixture-only".to_owned().into()));
    profile.api_key_id = Some(key);
    Ok((profile, wires))
}

async fn gemini_snapshot_config(
    profile: config::Profile,
    model: &str,
    admitted: aw::catalog::AdmittedRequest,
    wire: Request,
) -> aw::Result<Value> {
    use aw_agent_core::{Agent, AgentOptions, Generate};
    use std::sync::Arc;

    let http = HttpProvider::new(profile, Duration::from_secs(2))?;
    let mut agent = Agent::builder()
        .model(Arc::new(http), AgentOptions::new("work", model))
        .build()?;
    let turn = agent
        .generate(Generate::text("question").settings(admitted))
        .await?
        .into_record();
    assert_eq!(turn.answer, "ok");
    let (headers, body) = wire.await.unwrap();
    let id = model.strip_prefix("models/").unwrap_or(model);
    assert!(headers.starts_with(&format!("POST /models/{id}:streamGenerateContent?alt=sse ")));
    Ok(body["generationConfig"].clone())
}

#[tokio::test]
async fn gemini_strips_models_prefix_only_on_the_wire() -> aw::Result<()> {
    use aw::catalog::{Cache, ModelInfo, ModelOrigin};
    use aw::config::{GenerationOptions::Gemini, OptionSource, Reset};

    let (mut profile, wires) = gemini_script(2).await?;
    profile.policy.defaults.capabilities.tools = Some(true);
    let bare = "gemini-2.5-flash";
    let prefixed = "models/gemini-2.5-flash";
    for (id, limit) in [(bare, 128), (prefixed, 256)] {
        let caps = profile.model_capabilities.entry(id.into()).or_default();
        caps.context_tokens = Some(limit);
    }
    let request = config::RequestOptions {
        max_tokens: Some(192),
        ..Default::default()
    };
    assert!(matches!(
        profile.resolve_request(bare, &request),
        Err(aw::Error::Unavailable(
            "max_tokens exceeds selected model capacity"
        ))
    ));

    let dir = test_support::temp_dir("gemini-prefix");
    let cache = Cache::at(&dir);
    // Native discovery returns the bare ID. It cannot admit a prefixed alias.
    let mut info = ModelInfo::configured(bare.into());
    info.origin = ModelOrigin::ProviderDiscovery;
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    // A cached SDK observation may predate native discovery path checks.
    let mut nested = info.clone();
    nested.id = format!("models/{prefixed}");
    cache.store(&profile, vec![info.clone(), nested], now)?;
    assert_eq!(cache.for_setup(&profile).await?, [bare]);
    assert_eq!(cache.view(&profile)?.models.len(), 1);
    assert!(matches!(
        cache.admit_request(&profile, prefixed, request.clone()),
        Err(aw::Error::Unavailable(
            "selected model missing from discovery snapshot"
        ))
    ));

    let budget = |thinking_budget| Gemini { thinking_budget };
    profile.options = Some(budget(128));
    profile.model_options.insert(prefixed.into(), budget(0));

    // Synthetic SDK observations for two exact IDs, not native discovery aliases.
    info.supports_thinking = Some(true);
    info.supports_tools = Some(false);
    let mut alias = info.clone();
    alias.id = prefixed.into();
    alias.supports_thinking = Some(false);
    alias.supports_tools = None;
    cache.store(&profile, vec![info, alias], now)?;

    let reset = config::RequestOptions {
        reset: [Reset::Options].into(),
        ..request.clone()
    };
    let default = profile.resolve_request(prefixed, &reset)?;
    assert_eq!((default.options, default.thinking), (None, Some(true)));
    assert!(matches!(
        cache.admit_request(&profile, prefixed, reset),
        Err(aw::Error::Unavailable(
            "active thinking unavailable on selected model"
        ))
    ));

    // A local correction changes the display, not the snapshot refusal.
    let detail = cache.detail(&profile, bare)?.unwrap();
    assert_eq!(detail.model.projected.tools, Some(true));
    assert_eq!(detail.model.info.supports_tools, Some(false));
    let inherited = cache.admit_request(&profile, bare, Default::default())?;
    let exact = cache.admit_request(&profile, prefixed, request)?;
    assert_eq!(exact.contract().capabilities.context_tokens, Some(256));
    std::fs::remove_dir_all(dir)?;

    for ((id, admitted, source, tokens), wire) in [
        (bare, inherited, OptionSource::Connection, 128),
        (prefixed, exact, OptionSource::Model, 0),
    ]
    .into_iter()
    .zip(wires)
    {
        let local = profile.resolve_model(id)?;
        assert_eq!(local.capabilities.tools, Some(true));
        assert_eq!(admitted.contract().capabilities.tools, Some(id == prefixed));
        for contract in [local, admitted.contract()] {
            assert_eq!(contract.option_source, source);
            assert_eq!(contract.options, Some(budget(tokens)));
            assert_eq!(contract.thinking, Some(tokens != 0));
        }
        assert_eq!(admitted.contract().capabilities.thinking, Some(tokens != 0));

        let config = gemini_snapshot_config(profile.clone(), id, admitted, wire).await?;
        assert_eq!(
            config["thinkingConfig"],
            serde_json::json!({"thinkingBudget":tokens})
        );
        let limit = (id == prefixed).then(|| Value::from(192));
        assert_eq!(config.get("maxOutputTokens"), limit.as_ref());
    }
    Ok(())
}

#[tokio::test]
async fn flash_lite_dynamic_budget_requires_thinking() -> aw::Result<()> {
    use aw::catalog::{Cache, ModelInfo, ModelOrigin};
    use aw::config::{GenerationOptions::Gemini, RequestOptions};

    let (profile, wire) = gemini_fixture().await?;
    let dir = test_support::temp_dir("flash-lite-dynamic");
    let cache = Cache::at(&dir);
    let mut info = ModelInfo::configured(FLASH_LITE.into());
    info.origin = ModelOrigin::ProviderDiscovery;
    info.supports_thinking = Some(false);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    cache.store(&profile, vec![info.clone()], now)?;
    let admit = |options| {
        cache.admit_request(
            &profile,
            FLASH_LITE,
            RequestOptions {
                options,
                ..Default::default()
            },
        )
    };
    for options in [None, Some(Gemini { thinking_budget: 0 })] {
        let off = admit(options)?.contract();
        assert_eq!((off.thinking, off.options), (Some(false), options));
    }
    let dynamic = Some(Gemini {
        thinking_budget: -1,
    });
    assert!(matches!(
        admit(dynamic),
        Err(aw::Error::Unavailable(
            "active thinking unavailable on selected model"
        ))
    ));

    info.supports_thinking = Some(true);
    cache.store(&profile, vec![info], now)?;
    let admitted = admit(dynamic)?;
    assert_eq!(admitted.contract().thinking, Some(true));
    std::fs::remove_dir_all(dir)?;
    assert_eq!(
        gemini_snapshot_config(profile, FLASH_LITE, admitted, wire).await?["thinkingConfig"],
        serde_json::json!({"thinkingBudget":-1})
    );
    Ok(())
}

#[tokio::test]
async fn gemini_snapshot_reasoning_defaults_allow_independent_temperature() -> aw::Result<()> {
    use aw::catalog::{Cache, ModelInfo, ModelOrigin, ReasoningInfo};

    let (mut profile, wire) = gemini_fixture().await?;
    profile.temperature = Some(0.4);
    let model = "gemini-fixture";
    let local = profile.resolve_request(model, &Default::default())?;
    assert_eq!((local.temperature, local.thinking), (Some(0.4), None));

    let dir = test_support::temp_dir("gemini-defaults");
    let cache = Cache::at(&dir);
    let mut info = ModelInfo::configured(model.into());
    info.origin = ModelOrigin::ProviderDiscovery;
    info.supports_thinking = Some(true);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    let mut denied = profile.clone();
    denied.capabilities.thinking = Some(false);
    // Explicit SDK observations, not an inferred default for this model ID.
    let observe = |reasoning| {
        let mut row = info.clone();
        row.facets.reasoning = Some(reasoning);
        cache.store(&profile, vec![row], now)?;
        assert!(matches!(
            cache.admit_request(&denied, model, Default::default()),
            Err(aw::Error::Unavailable(
                "default model reasoning conflicts with request"
            ))
        ));
        cache.admit_request(&profile, model, Default::default())
    };
    let default_on = observe(ReasoningInfo {
        default_enabled: Some(true),
        ..Default::default()
    })?;
    observe(ReasoningInfo {
        mandatory: Some(true),
        ..Default::default()
    })?;
    std::fs::remove_dir_all(dir)?;

    assert_eq!(
        gemini_snapshot_config(profile, model, default_on, wire).await?,
        serde_json::json!({"temperature":0.4})
    );
    Ok(())
}

#[tokio::test]
async fn flash_lite_default_off_is_not_a_wire_switch() -> aw::Result<()> {
    use aw::catalog::{Cache, ModelInfo, ModelOrigin, ReasoningInfo};
    use aw::config::{GenerationOptions::Gemini, ReasoningEffort, RequestOptions, Reset};

    let (unrestricted, wire) = gemini_fixture().await?;
    let mut profile = unrestricted.clone();
    profile.capabilities.thinking = Some(false);
    let local = profile.resolve_request(FLASH_LITE, &Default::default())?;
    assert_eq!((local.thinking, local.options), (Some(false), None));
    let dir = test_support::temp_dir("flash-lite-default");
    let cache = Cache::at(&dir);
    let mut info = ModelInfo::configured(FLASH_LITE.into());
    info.origin = ModelOrigin::ProviderDiscovery;
    info.supports_thinking = Some(true);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    cache.store(&profile, vec![info.clone()], now)?;
    cache.admit_request(&profile, FLASH_LITE, Default::default())?;

    info.facets.reasoning = Some(ReasoningInfo {
        default_enabled: Some(true),
        ..Default::default()
    });
    cache.store(&profile, vec![info.clone()], now)?;
    cache.admit_request(&unrestricted, FLASH_LITE, Default::default())?;
    let omitted = cache.admit_request(&profile, FLASH_LITE, Default::default());
    let mut inherited = profile.clone();
    inherited.options = Some(Gemini { thinking_budget: 0 });
    cache.admit_request(&inherited, FLASH_LITE, Default::default())?;
    let reset = cache.admit_request(
        &inherited,
        FLASH_LITE,
        RequestOptions {
            reset: [Reset::Options].into(),
            ..Default::default()
        },
    );
    let checks = [omitted, reset].map(|r| r.map(|_| ()));
    assert!(
        checks.iter().all(|r| matches!(
            r,
            Err(aw::Error::Unavailable(
                "default model reasoning conflicts with request"
            ))
        )),
        "{checks:?}"
    );

    let off = RequestOptions {
        reasoning_effort: Some(ReasoningEffort::Instant),
        ..Default::default()
    };
    let disabled = cache.admit_request(&profile, FLASH_LITE, off.clone())?;
    info.facets.reasoning.as_mut().unwrap().mandatory = Some(true);
    cache.store(&profile, vec![info], now)?;
    for request in [
        cache.admit_request(&unrestricted, FLASH_LITE, Default::default()),
        cache.admit_request(&profile, FLASH_LITE, off),
    ] {
        assert!(matches!(
            request,
            Err(aw::Error::Unavailable("selected model requires reasoning"))
        ));
    }
    std::fs::remove_dir_all(dir)?;
    assert_eq!(
        gemini_snapshot_config(profile, FLASH_LITE, disabled, wire).await?,
        serde_json::json!({"thinkingConfig":{"thinkingBudget":0}})
    );
    Ok(())
}

#[tokio::test]
async fn gemini_pro_budget_above_flash_limit_respects_snapshot_controls() -> aw::Result<()> {
    use aw::catalog::{Cache, ModelInfo, ModelOrigin};
    use aw::config::{GenerationOptions::Gemini, RequestOptions};

    let (profile, wire) = gemini_fixture().await?;
    let flash = "gemini-2.5-flash";
    let pro = "gemini-2.5-pro";
    let budget = |thinking_budget| RequestOptions {
        options: Some(Gemini { thinking_budget }),
        ..Default::default()
    };
    profile.resolve_request(flash, &budget(24_576))?;
    let request = budget(24_577);
    assert!(matches!(
        profile.resolve_request(flash, &request),
        Err(aw::Error::Config(message)) if message == "unsupported thinking budget for selected Gemini model"
    ));
    assert_eq!(
        profile.resolve_request(pro, &request)?.options,
        request.options
    );

    let dir = test_support::temp_dir("gemini-pro-budget");
    let cache = Cache::at(&dir);
    let mut info = ModelInfo::configured(pro.into());
    info.origin = ModelOrigin::ProviderDiscovery;
    info.supports_thinking = Some(true);
    info.facets.supported_parameters = Some(vec![]);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    cache.store(&profile, vec![info.clone()], now)?;
    // An empty SDK parameter list excludes the budget, not Pro's inferred default.
    let inferred = cache
        .admit_request(&profile, pro, Default::default())?
        .contract();
    assert_eq!((inferred.thinking, inferred.options), (Some(true), None));
    assert!(matches!(
        cache.admit_request(&profile, pro, request.clone()),
        Err(aw::Error::Unavailable(
            "selected model rejects reasoning control"
        ))
    ));

    info.facets.supported_parameters = None;
    cache.store(&profile, vec![info], now)?;
    let admitted = cache.admit_request(&profile, pro, request)?;
    std::fs::remove_dir_all(dir)?;
    assert_eq!(
        gemini_snapshot_config(profile, pro, admitted, wire).await?,
        serde_json::json!({"thinkingConfig":{"thinkingBudget":24577}})
    );
    Ok(())
}

#[tokio::test]
async fn gemini_pro_effort_must_fit_both_model_and_snapshot() -> aw::Result<()> {
    use aw::catalog::{Cache, ModelInfo, ModelOrigin, ReasoningInfo};
    use aw::config::{ReasoningEffort, RequestOptions};

    let (profile, wire) = gemini_fixture().await?;
    let request = |level| RequestOptions {
        reasoning_effort: Some(level),
        ..Default::default()
    };
    let preview = "models/gemini-3-pro-preview";
    for model in ["gemini-3-pro", preview] {
        profile.resolve_request(model, &request(ReasoningEffort::High))?;
        assert!(matches!(
            profile.resolve_request(model, &request(ReasoningEffort::Medium)),
            Err(aw::Error::Config(_))
        ));
    }
    let dir = test_support::temp_dir("gemini-pro");
    let cache = Cache::at(&dir);
    let mut info = ModelInfo::configured(preview.into());
    info.origin = ModelOrigin::ProviderDiscovery;
    info.facets.reasoning = Some(ReasoningInfo {
        supported_efforts: Some(vec![Some("high".into())]),
        ..Default::default()
    });
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    cache.store(&profile, vec![info], now)?;
    let low = request(ReasoningEffort::Low);
    profile.resolve_request(preview, &low)?;
    assert!(matches!(
        cache.admit_request(&profile, preview, low),
        Err(aw::Error::Unavailable(
            "unsupported reasoning effort for selected model"
        ))
    ));
    let high = cache.admit_request(&profile, preview, request(ReasoningEffort::High))?;
    std::fs::remove_dir_all(dir)?;
    assert_eq!(
        gemini_snapshot_config(profile, preview, high, wire).await?,
        serde_json::json!({"thinkingConfig":{"thinkingLevel":"high"}})
    );
    Ok(())
}

async fn flash_lite_fixture(
    thinking_budget: i32,
) -> aw::Result<(config::Profile, config::RequestOptions, Request)> {
    use aw::config::GenerationOptions::Gemini;

    let (mut profile, wire) = gemini_fixture().await?;
    profile.options = Some(Gemini {
        thinking_budget: 128,
    });
    profile.validate()?;
    assert!(profile.resolve_model(FLASH_LITE).is_err());
    let request = config::RequestOptions {
        options: Some(Gemini { thinking_budget }),
        ..Default::default()
    };
    assert_eq!(
        profile.resolve_request(FLASH_LITE, &request)?.options,
        request.options
    );
    Ok((profile, request, wire))
}

#[tokio::test]
async fn gemini_request_budget_applies_to_visible_tools() -> aw::Result<()> {
    use aw_agent_core::{Agent, AgentOptions, PrincipalId, ToolEffect, ToolPolicy, TurnOptions};
    use std::sync::Arc;

    let (profile, request, wire) = flash_lite_fixture(0).await?;
    let http = aw::provider::LazyHttpProvider::new(profile, Duration::from_secs(3))?;
    let mut policy = ToolPolicy::default();
    policy.permit_host(PrincipalId::new("local")?, "echo", &ToolEffect::Unknown)?;
    let mut agent = Agent::builder()
        .model(Arc::new(http), AgentOptions::new("work", FLASH_LITE))
        .tool_policy(policy)
        .tool(compaction::Echo)
        .build()?;
    let options = TurnOptions::default().with_generation(request);
    let turn = agent
        .generate(options.generate("go"))
        .await
        .expect("visible Echo must use the request budget of 0, not the default of 128")
        .into_record();
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    let (_, body) = wire.await.unwrap();
    assert_eq!(
        body["generationConfig"]["thinkingConfig"]["thinkingBudget"],
        0
    );
    assert_eq!(body["tools"][0]["functionDeclarations"][0]["name"], "echo");
    assert_eq!(
        body["contents"][0]["parts"],
        serde_json::json!([{"text":"go"}])
    );
    assert!(matches!(
        agent.prompt("no override").await,
        Err(aw::Error::Config(_))
    ));
    Ok(())
}

#[cfg(feature = "prompt-image")]
const PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGNgAAAAAgABSK+kcQAAAABJRU5ErkJggg==";

#[cfg(feature = "prompt-image")]
#[tokio::test]
async fn gemini_snapshot_budget_applies_to_png_input() -> aw::Result<()> {
    use aw::catalog::{Cache, ModelInfo, ModelOrigin};
    use aw_agent_core::{Agent, AgentOptions, PromptMedia, PromptPart, TurnOptions};
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::sync::Arc;

    let (profile, request, wire) = flash_lite_fixture(512).await?;
    let dir = test_support::temp_dir("gemini-snapshot");
    let cache = Cache::at(&dir);
    let mut info = ModelInfo::configured(FLASH_LITE.into());
    info.origin = ModelOrigin::ProviderDiscovery;
    info.facets.input_modalities = Some(vec!["text".into(), "image".into()]);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    cache.store(&profile, vec![info], now)?;
    let admitted = cache.admit_request(&profile, FLASH_LITE, request)?;
    std::fs::remove_dir_all(dir)?;

    let mut options = TurnOptions::default().with_generation(admitted);
    options.parts.push(PromptPart::Media(
        PromptMedia::from_bytes(STANDARD.decode(PNG).unwrap()).unwrap(),
    ));
    let http = HttpProvider::new(profile, Duration::from_secs(3))?;
    let mut agent = Agent::builder()
        .model(Arc::new(http), AgentOptions::new("work", FLASH_LITE))
        .build()?;
    let turn = agent
        .generate(options.generate("look"))
        .await
        .expect("PNG input must use the admitted budget of 512, not the default of 128")
        .into_record();
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    let (_, body) = wire.await.unwrap();
    assert_eq!(
        body["generationConfig"]["thinkingConfig"]["thinkingBudget"],
        512
    );
    assert_eq!(
        body["contents"][0]["parts"][1]["inlineData"],
        serde_json::json!({"mimeType":"image/png","data":PNG})
    );
    Ok(())
}

#[cfg(feature = "prompt-image")]
#[tokio::test]
async fn openai_media_stays_on_the_current_user_despite_identical_history() -> aw::Result<()> {
    use aw::{catalog::RateUnit::*, metering::Gap};
    use aw_agent_core::{PromptMedia, PromptPart, TurnOptions};
    use base64::{engine::general_purpose::STANDARD, Engine};
    use serde_json::json;

    let options = TurnOptions {
        parts: vec![
            PromptPart::Media(PromptMedia::from_bytes(STANDARD.decode(PNG).unwrap()).unwrap()),
            PromptPart::Text("describe".into()),
        ],
        ..Default::default()
    };
    let prompt = TurnOptions::project_input_parts(&options.parts);
    assert_eq!(prompt, "[attachment image/png]\ndescribe");
    let plain = json!({"role":"user","content":prompt});
    let url = format!("data:image/png;base64,{PNG}");

    let chat = json!({"choices":[{"index":0,"delta":{"tool_calls":[{
        "index":0,"id":"call","type":"function","function":{"name":"echo","arguments":"{}"}
    }]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":7,"completion_tokens":2,
        "prompt_tokens_details":{"cached_tokens":3}}});
    let call = json!({"type":"function_call","id":"fc","call_id":"call","name":"echo",
        "arguments":"{}","status":"completed"});
    let stream = |body| (200, "text/event-stream", body);
    for (kind, replies, key, current, result) in [
        (
            config::ProviderKind::Openai,
            vec![
                stream(sse("prior")),
                stream(format!("data: {chat}\n\ndata: [DONE]\n\n").into_bytes()),
                stream(sse("seen")),
                stream(sse("next")),
            ],
            "messages",
            json!({"role":"user","content":[
                {"type":"image_url","image_url":{"url":url,"detail":"auto"}},
                {"type":"text","text":"describe"},
            ]}),
            json!({"role":"tool","tool_call_id":"call","content":"from-tool"}),
        ),
        (
            config::ProviderKind::OpenaiResponses,
            vec![
                compaction::answer("prior"),
                compaction::events("", vec![call]),
                compaction::answer("seen"),
                compaction::answer("next"),
            ],
            "input",
            json!({"role":"user","content":[
                {"type":"input_image","image_url":url,"detail":"auto"},
                {"type":"input_text","text":"describe"},
            ]}),
            json!({"type":"function_call_output","call_id":"call","output":"from-tool"}),
        ),
    ] {
        let (base, requests) = script(replies).await;
        let (mut agent, rx) = metered_echo_agent(kind, base)?;
        let prior = agent.prompt(&prompt).await?.into_record();
        assert_eq!(prior.outcome, Outcome::Completed, "{:?}", prior.error);
        let turn = agent.generate(options.generate("")).await?.into_record();
        assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
        assert_eq!(turn.answer, "seen");
        assert_eq!(turn.tool_records.len(), 1);
        assert_eq!(turn.prompt, prompt);
        assert!(!serde_json::to_string(&turn).unwrap().contains(PNG));
        assert_eq!(agent.prompt(&prompt).await?.into_record().answer, "next");

        let mut reports = rx.try_iter();
        for (round, request) in requests.into_iter().enumerate() {
            let (_, body) = request.await.unwrap();
            let messages = body[key].as_array().unwrap();
            let users: Vec<_> = messages.iter().filter(|m| m["role"] == "user").collect();
            match round {
                0 => assert_eq!(users, [&plain]),
                1 | 2 => assert_eq!(users, [&plain, &current], "{kind:?} round {round}"),
                _ => assert_eq!(users, [&plain, &plain, &plain]),
            }
            let images = usize::from(matches!(round, 1 | 2));
            assert_eq!(body.to_string().matches(PNG).count(), images);
            let mut report = reports.next().unwrap();
            let usage = &report.observation.usage;
            assert_eq!(usage.input_images, Some(images as u64), "{kind:?}");
            if round == 1 && kind == config::ProviderKind::Openai {
                assert_eq!((usage.cache_read, usage.image_tokens), (Some(3), None));
                report.quote = Some(micro_quote(
                    "writer",
                    &[InputToken, OutputToken, CacheReadToken, ImageInput],
                ));
                let price = report.estimate();
                assert_eq!(
                    price.gaps,
                    [Gap::AmbiguousOverlap, Gap::MissingDetail(ImageToken)].into()
                );
                assert_eq!(price.subtotal_pico_usd, Some(1_000_000), "{price:?}");
                assert_eq!(price.lines.len(), 1);
                assert_eq!(price.lines[&ImageInput].quantity, 1);
                assert_eq!(price.total_pico_usd(), None);
            }
            if round == 2 {
                assert_eq!(messages.last(), Some(&result));
            }
        }
        assert!(reports.next().is_none());
    }
    Ok(())
}

#[cfg(feature = "prompt-image")]
#[tokio::test]
async fn native_media_binds_tool_context_without_overrides() -> aw::Result<()> {
    use aw::metering::Meter;
    use aw_agent_core::{
        Agent, AgentOptions, Error, InvocationContext, Message, PromptMedia, PromptPart, Provider,
        Role, Tool, TurnOptions,
    };
    use base64::{engine::general_purpose::STANDARD, Engine};
    use serde_json::json;
    use std::sync::{mpsc, Arc};

    const WHITE: &str =
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGP4DwABAQEAsTj2FAAAAABJRU5ErkJggg==";
    let image = |png: &str| {
        PromptPart::Media(PromptMedia::from_bytes(STANDARD.decode(png).unwrap()).unwrap())
    };
    let original = TurnOptions {
        parts: vec![image(PNG), PromptPart::Text("then".into()), image(WHITE)],
        ..Default::default()
    };
    let mut changed = original.clone();
    changed.parts.swap(0, 2);
    let prompt = TurnOptions::project_input_parts(&original.parts);
    assert_eq!(prompt, TurnOptions::project_input_parts(&changed.parts));

    let tools = [compaction::Echo.spec()];
    for (kind, call, answer, key, expected_user) in [
        (
            config::ProviderKind::Gemini,
            gemini_sse(json!({"functionCall":{"id":"a","name":"echo","args":{}}})),
            gemini_sse(json!({"text":"seen"})),
            "contents",
            json!({"role":"user","parts":[
                {"inlineData":{"mimeType":"image/png","data":PNG}},
                {"text":"then"},
                {"inlineData":{"mimeType":"image/png","data":WHITE}},
            ]}),
        ),
        (
            config::ProviderKind::Anthropic,
            messages_sse(
                json!({"type":"tool_use","id":"a","name":"echo","input":{}}),
                "tool_use",
            ),
            messages_sse(json!({"type":"text","text":"seen"}), "end_turn"),
            "messages",
            json!({"role":"user","content":[
                {"type":"image","source":{"type":"base64","media_type":"image/png","data":PNG}},
                {"type":"text","text":"then"},
                {"type":"image","source":{"type":"base64","media_type":"image/png","data":WHITE}},
            ]}),
        ),
    ] {
        let (base, mut requests) = script(vec![
            (200, "text/event-stream", call),
            (200, "text/event-stream", answer),
        ])
        .await;
        let (tx, rx) = mpsc::channel();
        let meter = Meter::new("work", move |r| {
            tx.send(r.observation.usage.input_images).unwrap()
        })?;
        let http = Arc::new(
            HttpProvider::new_with_credential(
                config::Profile::for_endpoint(kind, base),
                zeroize::Zeroizing::new("fixture".into()),
                Duration::from_secs(3),
            )?
            .with_meter(meter),
        );
        let agent = Agent::builder()
            .model(http.clone(), AgentOptions::new("work", "writer"))
            .build()?;
        let mut ctx = InvocationContext {
            identity: agent.default_selection()?.identity().clone(),
            turn_id: 1,
            ordinal: 1,
            purpose: Default::default(),
            scope: None,
        };
        let mut history = vec![Message::text(1024, Role::User, prompt.clone())];
        let first = http
            .invoke(
                ModelCall::bound(&ctx, &history, &tools, &original),
                &mut ModelOutput::new(&mut |_| Ok(())),
            )
            .await?;
        assert!(first.provider_context.is_some());
        let mut assistant = Message::text(1025, Role::Assistant, "");
        let (_, calls, private) = first.into_parts();
        assistant.tool_calls = calls;
        assistant.provider_context = private;
        let mut result = Message::text(1026, Role::Tool, "from-tool");
        result.tool_call_id = Some(assistant.tool_calls[0].id.clone());
        result.name = Some("echo".into());
        history.extend([assistant, result]);
        ctx.ordinal = 2;

        // The listener still has the real follow-up queued. Reject before dispatch.
        let bad = http
            .invoke(
                ModelCall::bound(&ctx, &history, &tools, &changed),
                &mut ModelOutput::new(&mut |_| Ok(())),
            )
            .await;
        assert!(matches!(bad, Err(Error::Denied(_))), "{kind:?}: {bad:?}");
        assert!(matches!(
            requests[1].try_recv(),
            Err(oneshot::error::TryRecvError::Empty)
        ));
        let good = http
            .invoke(
                ModelCall::bound(&ctx, &history, &tools, &original),
                &mut ModelOutput::new(&mut |_| Ok(())),
            )
            .await?;
        assert!(matches!(good.finish(), aw_agent_core::Finish::Answer));
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [Some(2), Some(2)]);
        for (round, request) in requests.into_iter().enumerate() {
            let (_, body) = request.await.unwrap();
            assert_eq!(body[key][0], expected_user, "{kind:?} round {round}");
            let payload = body.to_string();
            for png in [PNG, WHITE] {
                assert_eq!(payload.matches(png).count(), 1, "{kind:?} round {round}");
            }
        }
    }
    Ok(())
}

#[cfg(all(feature = "prompt-image", feature = "durable"))]
#[tokio::test]
async fn ollama_images_stay_on_the_original_turn_and_each_metered_request() -> aw::Result<()> {
    use aw::{
        catalog::{Cache, ModelInfo, ModelOrigin, RateUnit::*, ReportedRate, ReportedTariff},
        metering::{Gap, Meter},
    };
    use aw_agent_core::{
        Agent, AgentOptions, PrincipalId, PromptMedia, PromptPart, ToolEffect, ToolPolicy,
        TurnOptions,
    };
    use base64::{engine::general_purpose::STANDARD, Engine};
    use serde_json::json;
    use std::sync::Arc;

    let response = |prefix: &str, message| {
        let body = json!({"message":message,"done":true,"done_reason":"stop",
            "prompt_eval_count":7,"eval_count":2});
        (
            200,
            "application/x-ndjson",
            format!("{prefix}{body}\n").into_bytes(),
        )
    };
    let mixed = format!(
        "{}\n{}\n",
        json!({"model":"fixture","message":{"content":"mix"},"done":false}),
        json!({"model":"other","message":{"content":"ed"},"done":false}),
    );
    let (base, requests) = script(vec![
        response("", json!({"thinking":"private fixture","tool_calls":[{"function":{"name":"echo","arguments":{}}}]})),
        response("", json!({"content":"seen"})),
        response(&mixed, json!({"content":""})),
        response("", json!({"content":"plain"})),
    ]).await;
    let mut profile = config::Profile::for_endpoint(config::ProviderKind::Ollama, base);
    profile.think = Some(true);
    config::parse(
        "model_policy.user.providers.work.models.fixture.capabilities.image_input = true",
        None,
    )?
    .bind_model_policy("work", &mut profile);
    let dir = test_support::temp_dir("vision");
    let cache = Cache::at(&dir);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    // Synthetic evidence: /api/tags by itself supplies neither rates nor vision support.
    let mut model = ModelInfo::configured("fixture".into());
    model.origin = ModelOrigin::ProviderDiscovery;
    model.facets.input_modalities = Some(vec!["text".into()]);
    cache.store(&profile, vec![model.clone()], now)?;
    let options = TurnOptions {
        parts: vec![PromptPart::Media(
            PromptMedia::from_bytes(STANDARD.decode(PNG).unwrap()).unwrap(),
        )],
        ..Default::default()
    };
    // A personal correction changes the projection, not either hard refusal.
    let detail = cache.detail(&profile, "fixture")?.unwrap();
    assert_eq!((detail.fetched_at, detail.fresh), (Some(now), Some(true)));
    let view = detail.model;
    assert_eq!(view.local.capabilities.image_input, Some(true));
    assert_eq!(view.projected.image_input, Some(true));
    let mut denied = profile.clone();
    denied.capabilities.image_input = Some(false);
    assert!(matches!(
        denied.validate_model_options("fixture", &options),
        Err(aw::Error::Unavailable(_))
    ));
    let blocked = cache.admit_request(&profile, "fixture", Default::default())?;
    assert_eq!(blocked.contract().capabilities.image_input, Some(false));
    assert!(matches!(
        profile.validate_model_options("fixture", &options.clone().with_generation(blocked)),
        Err(aw::Error::Unavailable(_))
    ));

    model.facets.input_modalities = None;
    let mut card = ReportedTariff::default();
    for (unit, price) in [
        (InputToken, "0.000001"),
        (OutputToken, "0.000002"),
        (ImageInput, "0.005"),
    ] {
        card.per_unit.insert(unit, ReportedRate::Usd(price.into()));
    }
    model.facets.tariff = Some(card);
    cache.store(&profile, vec![model], now)?;
    let options =
        options.with_generation(cache.admit_request(&profile, "fixture", Default::default())?);
    let (tx, rx) = std::sync::mpsc::channel();
    let meter = Meter::new("work", move |report| tx.send(report).unwrap())?
        .with_rates(&cache, &profile, "fixture")?;
    std::fs::remove_dir_all(dir)?;
    let http = HttpProvider::new(profile, Duration::from_secs(3))?.with_meter(meter);
    let mut policy = ToolPolicy::default();
    policy.permit_host(PrincipalId::new("local")?, "echo", &ToolEffect::Unknown)?;
    let mut agent = Agent::builder()
        .model(Arc::new(http), AgentOptions::new("work", "fixture"))
        .tool_policy(policy)
        .tool(compaction::Echo)
        .build()?;
    let first = agent
        .generate(options.generate("Look"))
        .await?
        .into_record();
    assert_eq!(first.answer, "seen", "{:?}", first.error);
    assert!(!serde_json::to_string(&first).unwrap().contains(PNG));
    assert_eq!(agent.prompt("Mix").await?.into_record().answer, "mixed");
    assert_eq!(agent.prompt("Next").await?.into_record().answer, "plain");

    for (round, request) in requests.into_iter().enumerate() {
        let (_, body) = request.await.unwrap();
        let messages = body["messages"].as_array().unwrap();
        let with_images: Vec<_> = messages
            .iter()
            .filter(|m| m.get("images").is_some())
            .collect();
        let report = rx.try_recv().unwrap();
        let estimate = report.estimate();
        if round < 2 {
            assert_eq!(
                with_images,
                [&json!({"role":"user","content":"Look","images":[PNG]})]
            );
            assert_eq!(report.observation.usage.input_images, Some(1));
            assert!(
                estimate.gaps.contains(&Gap::MissingDetail(ImageToken)),
                "{estimate:?}"
            );
            assert_eq!(estimate.total_pico_usd(), None);
            assert!(!estimate.lines.contains_key(&InputToken));
            assert_eq!(estimate.lines[&ImageInput].quantity, 1);
            assert_eq!(estimate.subtotal_pico_usd, Some(5_004_000_000));
            if round == 1 {
                assert!(messages.iter().any(|m| m["thinking"] == "private fixture"));
                assert!(messages.iter().any(|m| m["tool_name"] == "echo"));
            }
        } else {
            assert!(with_images.is_empty());
            assert!(messages.iter().all(|m| m.get("thinking").is_none()));
            assert_eq!(report.observation.usage.input_images, Some(0));
            if round == 2 {
                assert!(
                    estimate.gaps.contains(&Gap::ConflictingRoute),
                    "{estimate:?}"
                );
                assert_eq!(estimate.total_pico_usd(), None);
                assert_eq!(estimate.subtotal_pico_usd, Some(11_000_000));
            } else {
                assert_eq!(estimate.estimated_micro_usd(), Some(11));
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn ollama_snapshot_checks_the_wire_switch_not_the_effort_preference() -> aw::Result<()> {
    use aw::catalog::{Cache, ModelInfo, ModelOrigin, ReasoningInfo};
    use aw::config::{ModelField, OverrideScope, ReasoningEffort, RequestOptions, Reset};
    use aw_agent_core::{Agent, AgentOptions, TurnOptions};
    use std::sync::Arc;

    let reply = br#"{"message":{"content":"ok"},"done":true,"done_reason":"stop"}"#;
    let (base, wires) = script(vec![(200, "application/x-ndjson", reply.to_vec()); 3]).await;
    let mut profile = config::Profile::for_endpoint(config::ProviderKind::Ollama, base);
    let writer = profile.policy.models.entry("writer".into()).or_default();
    writer.reasoning_effort = Some(ReasoningEffort::High);
    writer
        .overrides
        .insert(ModelField::Reasoning, [OverrideScope::Request].into());
    writer
        .overrides
        .insert(ModelField::Options, Default::default());
    let reset = RequestOptions {
        reset: [Reset::Reasoning].into(),
        ..Default::default()
    };

    // Synthetic SDK cache evidence, not metadata from Ollama's /api/tags.
    let dir = test_support::temp_dir("ollama-switch");
    let cache = Cache::at(&dir);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    let mut info = ModelInfo::configured("writer".into());
    info.origin = ModelOrigin::ProviderDiscovery;
    info.facets.reasoning = Some(ReasoningInfo {
        supported_efforts: Some(vec![Some("low".into())]),
        ..Default::default()
    });
    let admit = |request| cache.admit_request(&profile, "writer", request);
    let mut empty = info.clone();
    empty.facets.supported_parameters = Some(vec![]);
    cache.store(&profile, vec![empty], now)?;
    for request in [RequestOptions::default(), reset.clone()] {
        assert!(matches!(
            admit(request),
            Err(aw::Error::Unavailable(
                "selected model rejects reasoning control"
            ))
        ));
    }

    let mut unsupported = info.clone();
    unsupported.supports_thinking = Some(false);
    cache.store(&profile, vec![unsupported], now)?;
    assert!(matches!(
        admit(RequestOptions::default()),
        Err(aw::Error::Unavailable(
            "active thinking unavailable on selected model"
        ))
    ));

    let off = admit(reset)?;
    assert_eq!(off.contract().capabilities.thinking, Some(false));

    cache.store(&profile, vec![info], now)?;
    let high = admit(RequestOptions::default())?;
    std::fs::remove_dir_all(dir)?;

    let http = HttpProvider::new(profile, Duration::from_secs(2))?;
    let mut agent = Agent::builder()
        .model(Arc::new(http), AgentOptions::new("work", "writer"))
        .build()?;
    assert_eq!(
        high.contract().reasoning_effort,
        Some(ReasoningEffort::High)
    );
    assert_eq!(off.contract().reasoning_effort, None);
    let cases = [
        (TurnOptions::default().with_generation(high), true),
        (TurnOptions::default().with_generation(off), false),
        (TurnOptions::default(), true),
    ];
    for ((options, enabled), wire) in cases.into_iter().zip(wires) {
        let turn = agent
            .generate(options.generate("question"))
            .await?
            .into_record();
        assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
        assert_eq!(turn.answer, "ok");
        let (headers, body) = wire.await.unwrap();
        assert!(headers.starts_with("POST /api/chat "));
        assert_eq!(body["model"], "writer");
        assert_eq!(body["think"], enabled);
        for key in ["reasoning_effort", "effort", "reasoning", "options"] {
            assert!(body.get(key).is_none(), "unexpected {key}");
        }
    }
    Ok(())
}

fn metered_echo_agent(
    kind: config::ProviderKind,
    base: String,
) -> aw::Result<(
    aw_agent_core::Agent,
    std::sync::mpsc::Receiver<aw::metering::Attempt>,
)> {
    use aw_agent_core::{Agent, AgentOptions, PrincipalId, ToolEffect, ToolPolicy};
    use std::sync::Arc;

    let profile = config::Profile::for_endpoint(kind, base);
    let (tx, rx) = std::sync::mpsc::channel();
    let timeout = Duration::from_secs(3);
    let http = if kind == config::ProviderKind::Gemini {
        HttpProvider::new_with_credential(
            profile,
            zeroize::Zeroizing::new("fixture".into()),
            timeout,
        )?
    } else {
        HttpProvider::new(profile, timeout)?
    };
    let http = http.with_meter(aw::metering::Meter::new("work", move |report| {
        tx.send(report).unwrap()
    })?);
    let mut policy = ToolPolicy::default();
    policy.permit_host(PrincipalId::new("local")?, "echo", &ToolEffect::Unknown)?;
    let agent = Agent::builder()
        .model(Arc::new(http), AgentOptions::new("work", "writer"))
        .tool_policy(policy)
        .tool(compaction::Echo)
        .build()?;
    Ok((agent, rx))
}

async fn check_echo_release(
    kind: config::ProviderKind,
    replies: Vec<(u16, &str, Vec<u8>)>,
    accept: bool,
) -> aw::Result<()> {
    use aw::metering::Outcome as Dispatch;

    let (base, mut requests) = script(replies).await;
    let gemini = kind == config::ProviderKind::Gemini;
    let (mut agent, rx) = metered_echo_agent(kind, base)?;
    let turn = agent.prompt("hello").await?.into_record();
    let (_, body) = requests[0].try_recv().unwrap();
    let tool = &body["tools"][0];
    if gemini {
        assert_eq!(tool["functionDeclarations"][0]["name"], "echo");
    } else {
        assert_eq!(tool["function"]["name"], "echo");
    }
    let report = rx.try_recv().unwrap();
    assert_eq!(report.observation.usage.totals.output_tokens, Some(2));
    if accept {
        assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
        assert_eq!(turn.tool_records.len(), 1);
        assert_eq!(turn.invocations.len(), 2);
        assert_eq!(report.outcome, Dispatch::Terminal);
        let (_, body) = requests[1].try_recv().unwrap();
        if gemini {
            let result = body["contents"].as_array().unwrap().last().unwrap();
            let call = &result["parts"][0]["functionResponse"];
            assert_eq!(call["name"], "echo");
            assert_eq!(call["response"]["result"], "from-tool");
        } else {
            let result = body["messages"].as_array().unwrap().last().unwrap();
            assert_eq!(result["role"], "tool");
            assert_eq!(result["content"], "from-tool");
        }
        assert_eq!(rx.try_recv().unwrap().outcome, Dispatch::Terminal);
    } else {
        assert_eq!(turn.outcome, Outcome::Failed);
        assert!(turn.tool_records.is_empty());
        assert_eq!(turn.invocations.len(), 1);
        assert_eq!(report.outcome, Dispatch::Unconfirmed);
        assert_eq!(turn.answer, "ok");
        assert!(requests[1].try_recv().is_err());
    }
    assert!(rx.try_recv().is_err());
    Ok(())
}

#[tokio::test]
async fn gemini_calls_require_valid_reasons_and_complete_sse() -> aw::Result<()> {
    use serde_json::json;

    let mut call = json!({
        "candidates":[{"content":{"parts":[
            {"text":"ok"}, {"functionCall":{"id":"a","name":"echo","args":{}}}
        ]}}],
        "usageMetadata":{"promptTokenCount":7,"candidatesTokenCount":2}
    });
    let check = |stream: String, accept| {
        check_echo_release(
            config::ProviderKind::Gemini,
            vec![
                (200, "text/event-stream", stream.into_bytes()),
                (
                    200,
                    "text/event-stream",
                    gemini_sse(json!({"text":"after"})),
                ),
            ],
            accept,
        )
    };

    let stop = json!({"candidates":[{"finishReason":"STOP"}]});
    for (candidate, accept) in [
        (json!({"finishReason":null}), true),
        (json!({"finishReason":"FINISH_REASON_UNSPECIFIED"}), true),
        (
            json!({"content":{"parts":[{"text":"caption","inlineData":{"mimeType":"image/png","data":"AA=="}}]}}),
            false,
        ),
        (json!({"finishReason":"UNKNOWN"}), false),
        (json!({"finishReason":false}), false),
    ] {
        let interim = json!({"candidates":[candidate]});
        let stream = format!("data: {call}\n\ndata: {interim}\n\ndata: {stop}\n\n");
        check(stream, accept).await?;
    }

    call["candidates"][0]["finishReason"] = json!("STOP");
    let usage = json!({"usageMetadata":{"totalTokenCount":9}});
    let feedback = |reason: Value| {
        let event = json!({"promptFeedback":{"blockReason":reason}});
        format!("data: {event}\n\n")
    };
    for (tail, accept) in [
        (feedback(json!("BLOCK_REASON_UNSPECIFIED")), true),
        (feedback(json!(["SAFETY"])), false),
        (format!("data: {usage}\r\n\r\n: ping\n"), true),
        (format!("data: {usage}\n"), false),
        ("data:\n".into(), false),
        ("data: {\r\n".into(), false),
    ] {
        check(format!("data: {call}\n\n{tail}"), accept).await?;
    }
    Ok(())
}

#[tokio::test]
async fn chat_checks_choice_and_kind_across_tool_fragments() -> aw::Result<()> {
    use serde_json::json;

    let first = json!({"choices":[{"index":0,"delta":{"content":"ok","tool_calls":[{
        "index":0,"id":"a","type":"function","function":{"name":"echo","arguments":"{"}
    }]}}],"usage":{"completion_tokens":2}});
    for (index, kind, accept) in [
        (json!(0), json!("function"), true),
        (Value::Null, Value::Null, true),
        (json!("1"), Value::Null, false),
        (Value::Null, json!(false), false),
    ] {
        let last = json!({"choices":[{"index":index,"delta":{"tool_calls":[{
            "index":0,"type":kind,"function":{"arguments":"}"}
        }]},"finish_reason":"tool_calls"}]});
        let stream = format!("data: {first}\n\ndata: {last}\n\ndata: [DONE]\n\n");
        check_echo_release(
            config::ProviderKind::Openai,
            vec![
                (200, "text/event-stream", stream.into_bytes()),
                (200, "text/event-stream", sse("after")),
            ],
            accept,
        )
        .await?;
    }
    Ok(())
}

#[tokio::test]
async fn ollama_requires_consistent_completion_before_releasing_calls() -> aw::Result<()> {
    use serde_json::json;

    let call = |reason: Value| {
        json!({"message":{"content":"ok","tool_calls":[{"function":{
        "name":"echo","arguments":{}}}]},"done":true,"done_reason":reason,"eval_count":2})
    };
    let conflict =
        json!({"message":{"content":"extra"},"done":true,"done_reason":"length","eval_count":9});
    let followup = json!({"message":{"content":"after"},"done":true,"done_reason":"stop"});
    let reply = |body| (200, "application/x-ndjson", body);
    for (reason, tail, accept) in [
        (json!("stop"), b" \r\n\t".to_vec(), true),
        (json!(false), Vec::new(), false),
        (json!("stop"), conflict.to_string().into_bytes(), false),
        (json!("stop"), format!("{conflict}\n").into_bytes(), false),
        (json!("stop"), b"\xff\n".to_vec(), false),
    ] {
        let mut body = format!("{}\r\n", call(reason)).into_bytes();
        body.extend_from_slice(&tail);
        check_echo_release(
            config::ProviderKind::Ollama,
            vec![reply(body), reply(followup.to_string().into_bytes())],
            accept,
        )
        .await?;
    }
    Ok(())
}

#[tokio::test]
async fn rejected_tool_rounds_keep_independently_reported_usage() -> aw::Result<()> {
    use aw::{
        catalog::RateUnit::*,
        metering::{Gap, Outcome as Dispatch},
    };
    use serde_json::json;

    let ollama = json!({
        "done":true,"done_reason":"stop","prompt_eval_count":0,"eval_count":3,
        "message":{"role":"assistant","content":"","tool_calls":[
            {"function":{"name":"echo","arguments":{}}},
            {"function":{"name":"echo"}}
        ]}
    });
    let mut mixed = ollama.clone();
    mixed["message"]["tool_calls"]
        .as_array_mut()
        .unwrap()
        .truncate(1);
    mixed["message"]["images"] = json!(["AA=="]);
    let anthropic = |stop: &str, closed: bool| {
        let body = messages_sse_with_usage(
            json!({"type":"tool_use","id":"a","name":"echo","input":{}}),
            stop,
            json!({"input_tokens":7,"output_tokens":1}),
            json!({"output_tokens":2}),
            closed,
        );
        (
            config::ProviderKind::Anthropic,
            (200, "text/event-stream", body),
            7,
            2,
        )
    };
    for (kind, reply, input, output) in [
        (
            config::ProviderKind::Ollama,
            (
                200,
                "application/x-ndjson",
                format!("{ollama}\n").into_bytes(),
            ),
            0,
            3,
        ),
        (
            config::ProviderKind::Ollama,
            (
                200,
                "application/x-ndjson",
                format!("{mixed}\n").into_bytes(),
            ),
            0,
            3,
        ),
        anthropic("refusal", true),
        anthropic("refusal", false),
        anthropic("tool_use", false),
    ] {
        let (base, mut requests) = script(vec![reply, (400, "text/plain", Vec::new())]).await;
        let (mut agent, rx) = metered_echo_agent(kind, base)?;
        let turn = agent.prompt("hello").await?.into_record();
        assert_eq!(turn.outcome, Outcome::Failed, "{kind:?}");
        assert!(turn.tool_records.is_empty());
        assert_eq!(turn.invocations.len(), 1);
        let (_, body) = requests[0].try_recv().unwrap();
        assert_eq!(body["tools"].as_array().unwrap().len(), 1);
        assert!(requests[1].try_recv().is_err());

        let mut report = rx.try_recv().unwrap();
        assert!(rx.try_recv().is_err());
        assert_eq!(report.outcome, Dispatch::Unconfirmed);
        let usage = &report.observation.usage.totals;
        assert_eq!(usage.input_tokens, Some(input));
        assert_eq!(usage.output_tokens, Some(output));
        report.quote = Some(micro_quote("writer", &[InputToken, OutputToken]));
        let estimate = report.estimate();
        assert_eq!(estimate.gaps, [Gap::UnconfirmedStream].into());
        assert_eq!(
            estimate.subtotal_pico_usd,
            Some((input + output) * 1_000_000)
        );
        assert_eq!(estimate.total_pico_usd(), None);
    }
    Ok(())
}

#[tokio::test]
async fn ollama_stream_and_usage() {
    let body="{\"message\":{\"content\":\"hello\"},\"done\":false}\n{\"message\":{\"content\":\" world\"},\"done\":true,\"done_reason\":\"stop\",\"eval_count\":2}";
    let (base, request) = fixture(200, "application/x-ndjson", body.as_bytes().to_vec()).await;
    let mut p = config::builtins().remove("ollama").unwrap();
    p.base_url = base;
    let provider = HttpProvider::new(p, Duration::from_secs(2)).unwrap();
    let mut c = Conversation::new("".into()).unwrap();
    let t = c
        .send(
            &provider,
            "fixture",
            "model",
            "question".into(),
            Duration::from_secs(5),
            1024,
            pending(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(t.outcome, Outcome::Completed);
    assert_eq!(t.answer, "hello world");
    assert_eq!(t.meta.as_ref().unwrap().usage.output_tokens, Some(2));
    let (_, sent) = request.await.unwrap();
    assert_eq!(sent["think"], false);
}
#[tokio::test]
async fn retry_only_a_refused_connection_and_classify_private_limits() -> aw::Result<()> {
    use aw_agent_core::{Agent, AgentOptions};
    use std::sync::Arc;

    let make_agent = |url| {
        let mut profile = config::builtins().remove("llama").unwrap();
        profile.base_url = url;
        let provider = HttpProvider::new(profile, Duration::from_secs(2))?;
        let mut agent = Agent::builder()
            .model(Arc::new(provider), AgentOptions::new("fixture", "model"))
            .build()?;
        agent.set_pre_dispatch_retries(1)?;
        Ok::<_, aw::Error>(agent)
    };

    // Reserve the port without listening. No DNS, live credentials or
    // race against another process reusing a dropped listener's address.
    let socket = tokio::net::TcpSocket::new_v4()?;
    socket.bind("127.0.0.1:0".parse().unwrap())?;
    let mut agent = make_agent(format!("http://{}", socket.local_addr()?))?;
    let t = agent.prompt("test").await?.into_record();
    assert_eq!(t.invocations.len(), 2, "{:?}", t.error);
    assert!(t.invocations.iter().all(|i| i.outcome == "not_dispatched"));

    for (code, expected) in [
        ("insufficient_quota", "quota exhausted"),
        ("rate_limit_exceeded", "rate limit reached"),
        ("not_recognized", "rate or quota limit reached"),
    ] {
        let body = serde_json::json!({"error":{"code":code,"message":"PRIVATE_MESSAGE"}});
        let (base, _) = fixture(429, "application/json", serde_json::to_vec(&body).unwrap()).await;
        let mut agent = make_agent(base)?;
        let t = agent.prompt("test").await?.into_record();
        assert_eq!(t.invocations.len(), 1);
        assert_eq!(t.invocations[0].outcome, "failed_or_cancelled");
        let message = t.error.unwrap();
        assert!(message.contains(expected), "{message}");
        assert!(!message.contains("PRIVATE_MESSAGE"));
    }
    Ok(())
}

#[tokio::test]
async fn provider_wait_is_timing_not_credit_or_dispatch_proof() -> aw::Result<()> {
    use aw::provider::Provider;
    use aw_agent_core::{
        retry::{Failure, FailureEvidence},
        Message, PreDispatchRetryPolicy, Role,
    };
    use std::time::SystemTime;

    let messages = [Message::text(1, Role::User, "test")];
    let policy = PreDispatchRetryPolicy::new(2)?;
    for (status, code, expected) in [
        (429, "rate_limit_exceeded", Failure::RateLimited),
        (429, "insufficient_quota", Failure::QuotaExhausted),
        (429, "unrecognized", Failure::RateOrQuota),
        (402, "insufficient_credits", Failure::CreditExhausted),
        (402, "rate_limit_exceeded", Failure::PaymentRequired),
        (400, "billing_hard_limit_reached", Failure::QuotaExhausted),
        (401, "insufficient_credits", Failure::Credentials),
        (403, "rate_limit_exceeded", Failure::Access),
    ] {
        let body = serde_json::json!({"error":{
            "code":code, "message":"PRIVATE insufficient_credits rate_limit_exceeded",
            "status":"rate_limit_exceeded", "request_id":"PRIVATE"
        }});
        // A loopback OpenAI-compatible endpoint isn't an OpenAI destination.
        let (base, _) = fixture(
            status,
            "application/json\r\nRetry-After: 120\r\nx-ratelimit-reset-tokens: 3h",
            serde_json::to_vec(&body).unwrap(),
        )
        .await;
        let profile = config::Profile::for_endpoint(config::ProviderKind::Openai, base);
        let provider = HttpProvider::new(profile, Duration::from_secs(2))?;
        let delay = Duration::from_secs(120);
        let earliest = SystemTime::now() + delay;
        let error = provider
            .invoke(
                ModelCall::direct("m", &messages, &[]),
                &mut ModelOutput::new(&mut |_| Ok(())),
            )
            .await
            .unwrap_err();
        assert!(matches!(&error, aw::Error::Http { status: got, .. } if *got == status));
        assert!(!format!("{error:?}").contains("PRIVATE"));
        let evidence = FailureEvidence::from_error(&error);
        assert_eq!(evidence.cause, expected);
        assert!((earliest..=SystemTime::now() + delay).contains(&evidence.not_before.unwrap()));
        assert_eq!(evidence.temporary(), expected == Failure::RateLimited);
        assert!(!policy.allow(&error, false, 0, 1));
    }
    Ok(())
}

#[tokio::test]
async fn status_body_is_not_echoed() {
    let (base, _) = fixture(
        401,
        "application/json",
        br#"{"error":"SECRET_API_KEY"}"#.to_vec(),
    )
    .await;
    let mut p = config::builtins().remove("llama").unwrap();
    p.base_url = base;
    let provider = HttpProvider::new(p, Duration::from_secs(2)).unwrap();
    let mut c = Conversation::new("".into()).unwrap();
    let t = c
        .send(
            &provider,
            "fixture",
            "model",
            "question".into(),
            Duration::from_secs(5),
            1024,
            pending(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(t.outcome, Outcome::Failed);
    assert!(!t.error.as_ref().unwrap().contains("SECRET_API_KEY"));
    assert!(t.error.as_ref().unwrap().contains("401"));
}
#[tokio::test]
async fn truncated_stream_does_not_pollute_context() {
    let (base, _) = fixture(
        200,
        "text/event-stream",
        b"data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\n".to_vec(),
    )
    .await;
    let mut p = config::builtins().remove("llama").unwrap();
    p.base_url = base;
    let provider = HttpProvider::new(p, Duration::from_secs(2)).unwrap();
    let mut c = Conversation::new("".into()).unwrap();
    let t = c
        .send(
            &provider,
            "fixture",
            "model",
            "question".into(),
            Duration::from_secs(5),
            1024,
            pending(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(t.answer, "partial");
    assert_eq!(t.outcome, Outcome::Failed);
    assert_eq!(c.messages_for("next").unwrap().len(), 1);
}
#[tokio::test]
async fn redirects_are_not_followed() {
    let (base, _) = fixture(302, "text/plain", b"redirect".to_vec()).await;
    let mut p = config::builtins().remove("llama").unwrap();
    p.base_url = base;
    let provider = HttpProvider::new(p, Duration::from_secs(2)).unwrap();
    let mut c = Conversation::new("".into()).unwrap();
    let t = c
        .send(
            &provider,
            "fixture",
            "model",
            "question".into(),
            Duration::from_secs(5),
            1024,
            pending(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert!(t.error.as_ref().unwrap().contains("302"));
}
#[tokio::test]
async fn non_streaming_response_is_explicitly_rejected() {
    let (base, _) = fixture(200, "application/json", b"{}".to_vec()).await;
    let mut p = config::builtins().remove("llama").unwrap();
    p.base_url = base;
    let provider = HttpProvider::new(p, Duration::from_secs(2)).unwrap();
    let mut c = Conversation::new("".into()).unwrap();
    let t = c
        .send(
            &provider,
            "fixture",
            "model",
            "question".into(),
            Duration::from_secs(5),
            1024,
            pending(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(t.outcome, Outcome::Failed);
    assert!(t.error.as_ref().unwrap().contains("SSE"));
}
