//! Actual loopback HTTP integration fixtures. No provider accounts are used.
use aw::{
    config,
    conversation::{Conversation, Outcome},
    provider::HttpProvider,
};
use serde_json::Value;
use std::{future::pending, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::oneshot,
};

async fn fixture(
    status: u16,
    content_type: &str,
    body: Vec<u8>,
) -> (String, oneshot::Receiver<(String, Value)>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = oneshot::channel();
    let content_type = content_type.to_owned();
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        let mut buffer = [0u8; 1024];
        loop {
            let n = socket.read(&mut buffer).await.unwrap();
            if n == 0 {
                return;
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
                    let _ = tx.send((headers.into_owned(), value));
                    break;
                }
            }
        }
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
    });
    (format!("http://{addr}"), rx)
}
fn sse(text: &str) -> Vec<u8> {
    format!("data: {}\r\n\r\ndata: {{\"choices\":[{{\"index\":0,\"delta\":{{}},\"finish_reason\":\"stop\"}}]}}\n\ndata: [DONE]\n\n",serde_json::json!({"choices":[{"index":0,"delta":{"content":text}}]})).into_bytes()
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
        .stream(&messages, "deploy-1", &mut |t| {
            answer.push_str(t);
            Ok(())
        })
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
                .stream(
                    &[aw::conversation::Message::text(
                        1,
                        aw_agent_core::Role::User,
                        "hello",
                    )],
                    &model,
                    &mut |t| {
                        answer.push_str(t);
                        Ok(())
                    },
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
async fn text_runtime_contract_survives_a_different_listener() {
    use aw::provider::Provider;
    let (base, request) = fixture(200, "text/event-stream", sse("local answer")).await;
    let mut p = config::Preset::named("zerogravity").unwrap().profile();
    p.apply_api_overrides(None, Some(&format!("{base}/v1")), None)
        .unwrap();
    assert!(!p.supports_tools());
    assert!(
        config::Profile::for_endpoint(config::ProviderKind::Openai, &p.base_url).supports_tools()
    );
    p.reasoning_effort = Some(config::ReasoningEffort::High);
    assert!(p.validate().is_err());
    p.reasoning_effort = Some(config::ReasoningEffort::Instant);
    let provider = HttpProvider::new(p, Duration::from_secs(2)).unwrap();
    let mut text = String::new();
    provider
        .stream(
            &[aw::conversation::Message::text(
                1,
                aw_agent_core::Role::User,
                "question",
            )],
            "local",
            &mut |t| {
                text.push_str(t);
                Ok(())
            },
        )
        .await
        .unwrap();
    assert_eq!(text, "local answer");
    let (headers, body) = request.await.unwrap();
    assert!(headers.starts_with("POST /v1/chat/completions "));
    assert!(!headers.contains("authorization:"));
    assert!(body.get("tools").is_none() && body.get("reasoning_effort").is_none());
    assert_eq!(body["temperature"], 0);
    assert_eq!(body["stream_options"]["include_usage"], true);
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
