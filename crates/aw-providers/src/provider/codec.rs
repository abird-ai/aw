//! A credential-free projection and one bounded response per physical send.
use super::stream::{Body, Decoder, End, MAX_WIRE_BYTES};
use crate::{
    config::{Dialect, Profile},
    metering::{Observation, Outcome},
    Error, Result,
};
use aw_agent_core::{
    limits::bounded_json, ModelOutput, ModelReply, ModelRequest, OrderedMessages,
    ToolDeclarationEvidence,
};

/// Required response evidence, selected before encoding, not a retry policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResponseEvidence {
    /// Native terminal semantics. Usage can be partial or absent.
    Protocol,
    /// Exact model, response identity and a single terminal token report.
    /// Currently available only for streamed Chat with `include_usage`.
    /// Requires an explicit finish, ordered function slots and one `[DONE]`.
    /// A proven but unusable proposal can yield [`DecodedResponse::Rejected`].
    MeteredTokens,
}

/// A single-use JSON request body and its matching decoder. No client, key,
/// headers, destination selection, dispatch permission or durable state.
pub struct PreparedRequest {
    body: Vec<u8>,
    decoder: Decoder,
    router: bool,
}

impl PreparedRequest {
    /// Prepare public text history and function declarations offline. Private
    /// replay, live options and operation-specific credentials stay with their
    /// executor. The sender must independently authorize disclosure and send.
    pub fn new(
        profile: &Profile,
        request: &ModelRequest<'_>,
        evidence: ResponseEvidence,
    ) -> Result<Self> {
        let model = request.model();
        let messages = request.messages();
        let tools = request.tools();
        profile.validate()?;
        if !request.options().is_empty()
            || profile.oauth_connector.is_some()
            || messages.iter().any(|m| m.provider_context.is_some())
        {
            return Err(Error::Unavailable(
                "unsupported external request projection",
            ));
        }
        OrderedMessages::new(messages)?;
        let contract = profile.validate_generation(model, messages, tools)?;
        if contract.requires_replay() && !tools.is_empty() {
            return Err(Error::Unavailable("tool calls require private replay"));
        }
        if !tools.is_empty() {
            ToolDeclarationEvidence::from_specs(tools)?;
            for (i, tool) in tools.iter().enumerate() {
                if tool.name.is_empty()
                    || !tool.parameters.is_object()
                    || tools[..i].iter().any(|prior| prior.name == tool.name)
                {
                    return Err(Error::Protocol("invalid function declarations"));
                }
            }
        }
        let mut decoder = Decoder::new(profile.adapter(), profile, model, !tools.is_empty(), false);
        if evidence == ResponseEvidence::MeteredTokens {
            match &mut decoder {
                Decoder::Chat(chat) if profile.include_usage => chat.require_metering(model, tools),
                _ => return Err(Error::Unavailable("terminal token evidence unavailable")),
            }
        }
        let json = profile.encode_body(contract, messages, model, tools, None, None)?;
        let body = bounded_json(&json, MAX_WIRE_BYTES)
            .map_err(|_| Error::Limit("invalid or oversized provider request"))?;
        Ok(Self {
            body,
            decoder,
            router: contract.dialect == Dialect::Openrouter,
        })
    }

    /// Exact JSON bytes for this send. May contain private user input.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// After verifying the HTTP envelope, borrow a fresh observation and the
    /// attempt's bounded writer. If correction is possible, stage privately:
    /// discard provisional output on rejection or error. Never replay a send
    /// or publish a preview on the strength of a decoder result alone.
    pub fn decoder<'a, 'out>(
        self,
        observation: &'a mut Observation,
        out: &'a mut ModelOutput<'out>,
    ) -> Result<ResponseDecoder<'a, 'out>> {
        out.check()?;
        if *observation != Observation::default() {
            return Err(Error::Conflict("response needs a fresh observation"));
        }
        observation.router = self.router;
        observation.usage.input_images = Some(0);
        Ok(ResponseDecoder {
            body: Some(Body::new(self.decoder, End::Eof)),
            observation,
            out,
            outcome: Outcome::Unconfirmed,
        })
    }
}

/// A diagnosed proposal fault, not permission to repair or try again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProposalFault {
    InvalidArguments,
    UnofferedFunction,
}

/// Terminal evidence. A rejection exposes no executable calls, argument
/// bytes or private continuation. Usage stays in the send's observation.
#[derive(Debug)]
pub enum DecodedResponse {
    Reply(ModelReply),
    Rejected {
        call_count: usize,
        fault: ProposalFault,
    },
}

impl DecodedResponse {
    pub(super) fn into_reply(self) -> Result<ModelReply> {
        match self {
            Self::Reply(reply) => Ok(reply),
            Self::Rejected { .. } => Err(Error::Protocol("unusable tool proposal")),
        }
    }
}

/// Consumes bounded bytes synchronously. Drop on cancellation or transport
/// error: already observed usage survives, but no reply is released.
#[must_use]
pub struct ResponseDecoder<'a, 'out> {
    body: Option<Body>,
    observation: &'a mut Observation,
    out: &'a mut ModelOutput<'out>,
    outcome: Outcome,
}

impl ResponseDecoder<'_, '_> {
    /// Supply one borrowed chunk (or the entire body). Any failure is fatal.
    pub fn push(&mut self, chunk: &[u8]) -> Result<()> {
        let body = self
            .body
            .as_mut()
            .ok_or(Error::Protocol("response already rejected"))?;
        let result = body.push(chunk, Some(self.observation), None, &mut |s| {
            self.out.text(s)
        });
        if result.is_err() {
            self.body = None;
        }
        result.map(|_| ())
    }

    /// Call only upon clean transport EOF, never on timeout or a lost stream.
    pub fn finish(mut self) -> Result<DecodedResponse> {
        let body = self
            .body
            .take()
            .ok_or(Error::Protocol("response already rejected"))?;
        let response = body.finish(Some(self.observation), &mut |s| self.out.text(s))?;
        self.out.check()?;
        self.outcome = Outcome::Terminal;
        Ok(response)
    }
}

impl Drop for ResponseDecoder<'_, '_> {
    fn drop(&mut self) {
        self.observation.check_totals(self.outcome);
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        config::{Dialect, Profile, ProviderKind},
        metering::Observation,
        DecodedResponse, Error, Message, PreparedRequest, ProposalFault, ResponseEvidence, Result,
    };
    use aw_agent_core::{Finish, ModelOutput, ModelRequest, Role, ToolEffect, ToolSpec};
    use serde_json::{json, Value};

    const TEXT: &str = concat!(
        r#"data: {"id":"r","model":"m","choices":[{"index":0,"delta":{"content":"hé"},"finish_reason":"stop"}]}"#,
        "\r\n\r\n"
    );
    const USAGE: &str = concat!(
        r#"data: {"id":"r","model":"m","choices":[],"usage":{"prompt_tokens":7,"completion_tokens":2,"total_tokens":9,"prompt_tokens_details":{"cached_tokens":4},"completion_tokens_details":{"reasoning_tokens":1},"cost":0.000000010001}}"#,
        "\n\n"
    );
    const DONE: &str = "data: [DONE]\r\n\r\n";

    fn prepare(profile: &Profile, evidence: ResponseEvidence) -> Result<PreparedRequest> {
        let messages = [Message::text(1, Role::User, "go")];
        let tools = [ToolSpec {
            name: "read".into(),
            description: "read a path".into(),
            parameters: json!({"type":"object"}),
            effect: ToolEffect::Read,
        }];
        PreparedRequest::new(
            profile,
            &ModelRequest::new("m", &messages, &tools),
            evidence,
        )
    }

    fn metered() -> PreparedRequest {
        let mut profile = Profile::for_endpoint(ProviderKind::Openai, "https://test.invalid/v1");
        profile.api_key_env = Some("AW_UNUSED_CODEC_KEY".into());
        profile.dialect = Some(Dialect::Openrouter);
        profile.include_usage = true;
        prepare(&profile, ResponseEvidence::MeteredTokens).unwrap()
    }

    fn decode(
        prepared: PreparedRequest,
        chunks: impl IntoIterator<Item = impl AsRef<[u8]>>,
        observation: &mut Observation,
        stage: &mut String,
    ) -> Result<DecodedResponse> {
        let mut sink = |text: &str| {
            stage.push_str(text);
            Ok(())
        };
        let mut out = ModelOutput::new(&mut sink);
        let mut decoder = prepared.decoder(observation, &mut out)?;
        for chunk in chunks {
            decoder.push(chunk.as_ref())?;
        }
        decoder.finish()
    }

    fn chat(body: &str) -> Result<DecodedResponse> {
        decode(
            metered(),
            [body],
            &mut Observation::default(),
            &mut String::new(),
        )
    }

    #[test]
    fn prepared_body_and_metered_answer_are_independent_of_chunking() {
        let prepared = metered();
        let request: Value = serde_json::from_slice(prepared.body()).unwrap();
        assert_eq!(request["model"], "m");
        assert_eq!(request["tools"][0]["function"]["name"], "read");
        assert_eq!(request["stream_options"]["include_usage"], true);
        assert!(!request.to_string().contains("AW_UNUSED_CODEC_KEY"));
        let body = [TEXT, USAGE, DONE].concat();
        for size in [body.len(), 1, 13] {
            let mut obs = Observation::default();
            let mut text = String::new();
            let response = decode(metered(), body.as_bytes().chunks(size), &mut obs, &mut text);
            let DecodedResponse::Reply(reply) = response.unwrap() else {
                panic!("expected answer");
            };
            assert!(matches!(reply.finish(), Finish::Answer));
            assert_eq!(text, "hé");
            assert_eq!(reply.usage(), &obs.usage.totals);
            assert_eq!(obs.reported_total(), Some(9));
            assert_eq!(obs.usage.cache_read, Some(4));
            assert_eq!(obs.usage.reasoning, Some(1));
            assert_eq!(obs.reported_charge.unwrap().pico, 10001);
            assert!(!obs.invalid_usage);
        }
    }

    #[test]
    fn native_terminations_need_no_chat_evidence() {
        for (kind, body) in [
            (ProviderKind::Ollama, r#"{"message":{"content":"ok"},"done":true}"#),
            (ProviderKind::Gemini, "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"ok\"}]},\"finishReason\":\"STOP\"}]}\n\n"),
            (ProviderKind::Openai, "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n"),
        ] {
            let profile = Profile::for_endpoint(kind, "https://test.invalid/v1");
            assert!(prepare(&profile, ResponseEvidence::MeteredTokens).is_err());
            let prepared = prepare(&profile, ResponseEvidence::Protocol).unwrap();
            let mut text = String::new();
            let mut obs = Observation::default();
            let result = decode(prepared, body.as_bytes().chunks(1), &mut obs, &mut text);
            assert!(matches!(result, Ok(DecodedResponse::Reply(_))), "{result:?}");
            assert_eq!(text, "ok");
            assert_eq!(obs.reported_total(), None);
        }
    }

    #[test]
    fn unsupported_payloads_cannot_be_dropped_to_release_text_or_calls() {
        use ProviderKind::*;
        for (kind, body) in [
            (
                Gemini,
                r#"data: {"candidates":[{"content":{"parts":[{"text":"caption","inlineData":{"mimeType":"image/png","data":"AA=="}}]},"finishReason":"STOP"}],"usageMetadata":{"candidatesTokenCount":3}}"#,
            ),
            (
                Gemini,
                r#"data: {"candidates":[{"content":{"parts":[{"functionCall":{"name":"read","args":{}},"fileData":{"fileUri":"hidden"}}]},"finishReason":"STOP"}],"usageMetadata":{"candidatesTokenCount":3}}"#,
            ),
            (
                Gemini,
                r#"data: {"candidates":[{"content":{"parts":[{"thought":true,"functionCall":{"name":"read","args":{}}}]},"finishReason":"STOP"}],"usageMetadata":{"candidatesTokenCount":3}}"#,
            ),
            (
                Gemini,
                r#"data: {"candidates":[{"content":{"parts":[{"functionCall":{"name":"read","partialArgs":[{"jsonPath":"$.path","stringValue":"a"}]}}]},"finishReason":"STOP"}],"usageMetadata":{"candidatesTokenCount":3}}"#,
            ),
            (
                Ollama,
                r#"{"message":{"role":"user","content":"not an answer"},"done":true,"eval_count":3}"#,
            ),
            (
                Ollama,
                r#"{"message":{"content":"caption","images":["AA=="]},"done":true,"eval_count":3}"#,
            ),
            (
                OpenaiResponses,
                r#"data: {"type":"response.completed","response":{"output":[{"type":"image_generation_call","result":"AA=="}],"usage":{"output_tokens":3}}}"#,
            ),
        ] {
            let profile = Profile::for_endpoint(kind, "https://test.invalid/v1");
            let prepared = prepare(&profile, ResponseEvidence::Protocol).unwrap();
            let mut obs = Observation::default();
            let mut text = String::new();
            let wire = format!("{body}\n\n");
            let result = decode(prepared, wire.as_bytes().chunks(3), &mut obs, &mut text);
            assert!(matches!(result, Err(Error::Protocol(_))), "{result:?}");
            assert!(text.is_empty());
            assert_eq!(obs.usage.totals.output_tokens, Some(3));
        }
    }

    #[test]
    fn native_refusals_are_not_answers_or_permission_to_release_calls() {
        let native = |kind, body: &str| {
            let profile = Profile::for_endpoint(kind, "https://test.invalid/v1");
            decode(
                prepare(&profile, ResponseEvidence::Protocol)?,
                body.as_bytes().chunks(3),
                &mut Observation::default(),
                &mut String::new(),
            )
        };
        let refusal = TEXT.replace("content", "refusal") + DONE;
        let responses = concat!(
            r#"data: {"type":"response.refusal.delta","delta":"no"}"#,
            "\n\n",
            r#"data: {"type":"response.completed","response":{"status":"completed"}}"#,
            "\n\n"
        );
        for result in [
            native(ProviderKind::Openai, &refusal),
            native(ProviderKind::OpenaiResponses, responses),
        ] {
            let DecodedResponse::Reply(reply) = result.unwrap() else {
                panic!("expected refusal");
            };
            assert!(matches!(reply.finish(), Finish::Refused));
        }
        for media in [
            r#"data: {"type":"response.audio.delta","delta":"AA=="}"#,
            r#"data: {"type":"response.output_item.done","item":{"type":"message","content":[{"type":"output_image"}]}}"#,
            r#"data: {"type":"response.content_part.added","part":{"type":"output_audio"}}"#,
        ] {
            let body = format!("{media}\n\n{responses}");
            assert!(native(ProviderKind::OpenaiResponses, &body).is_err());
        }
        let call = r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"read","arguments":"{}"}}]}}]}"#;
        for delta in [json!({"refusal":"no"}), json!([]), json!({"role":"user"})] {
            let end = json!({"choices":[{"delta":delta,"finish_reason":"tool_calls"}]});
            let body = format!("{call}\n\ndata: {end}\n\n{DONE}");
            assert!(native(ProviderKind::Openai, &body).is_err());
        }
    }

    #[test]
    fn ambiguous_envelopes_and_usage_never_qualify_for_correction() {
        let valid = [TEXT, USAGE, DONE].concat();
        for body in [
            valid.replace(r#""model":"m""#, r#""model":"other""#),
            valid.replacen(r#""id":"r""#, r#""id":"other""#, 1),
            valid.replace(r#""id":"r","#, ""),
            valid.replace(r#""index":0"#, r#""index":1"#),
            valid.replace("[{\"index\"", "[{}, {\"index\""),
            valid.replace(r#""stop""#, "null"),
            valid.replace(r#""stop""#, r#""unknown""#),
            valid.replace(r#""stop""#, r#""tool_calls""#),
            valid.replace(r#""content""#, r#""refusal":false,"content""#),
            valid.replace(
                r#""choices":[]"#,
                r#""delta":{"refusal":"no"},"choices":[]"#,
            ),
            valid.replace(r#""index":0"#, r#""function_call":{},"index":0"#),
            valid.replace(r#""content""#, r#""\u0063ontent":"hidden","content""#),
            valid.replace(
                r#""total_tokens":9"#,
                r#""total_tokens":9,"total_tokens":9"#,
            ),
            valid.replace(r#""total_tokens":9,"#, ""),
            valid.replace(r#""total_tokens":9"#, r#""total_tokens":10"#),
            valid.replace(
                r#""prompt_tokens":7"#,
                r#""prompt_tokens":18446744073709551615"#,
            ),
            valid.replace(r#""cached_tokens":4"#, r#""cached_tokens":8"#),
            valid.replace(
                r#""total_tokens":9"#,
                r#""total_tokens":9,"output_tokens_details":{"reasoning_tokens":42}"#,
            ),
            valid.replace(
                r#""reasoning_tokens":1"#,
                r#""reasoning_tokens":1,"audio_tokens":2"#,
            ),
            ["event: error\n", TEXT, USAGE, DONE].concat(),
            [TEXT, TEXT, USAGE, DONE].concat(),
            [USAGE, TEXT, DONE].concat(),
            [TEXT, USAGE, USAGE, DONE].concat(),
            [TEXT, DONE].concat(),
            [TEXT, USAGE].concat(),
            [TEXT, USAGE, DONE, DONE].concat(),
            [TEXT, USAGE, DONE, "unfinished"].concat(),
        ] {
            assert!(chat(&body).is_err(), "{body}");
        }
        let refusal = valid.replace("content", "refusal");
        let DecodedResponse::Reply(reply) = chat(&refusal).unwrap() else {
            panic!("expected refusal");
        };
        assert!(matches!(reply.finish(), Finish::Refused));
    }

    #[test]
    fn joined_arguments_and_original_identity_gate_the_whole_batch() {
        let proposal = |suffix: &str| {
            let start = json!({"index":0,"id":"a","type":"function",
                "function":{"name":"read","arguments":r#"{"x":1,"#}});
            let tail = json!({"index":0,"function":{"arguments":suffix}});
            let next = json!({"index":1,"id":"b","type":"function",
                "function":{"name":"read","arguments":"{}"}});
            let event = |calls: Value, finish: Value| {
                let chunk = json!({"id":"r","model":"m","choices":[{"index":0,
                    "delta":{"tool_calls":calls},"finish_reason":finish}]});
                format!("data: {chunk}\n\n")
            };
            event(json!([start]), Value::Null) + &event(json!([tail, next]), json!("tool_calls"))
        };
        let calls = proposal(r#""y":2}"#);
        let complete = |s: &str| chat(&[s, USAGE, DONE].concat());
        let DecodedResponse::Reply(reply) = complete(&calls).unwrap() else {
            panic!("expected calls");
        };
        assert_eq!(reply.tool_calls().len(), 2);
        assert_eq!(reply.tool_calls()[0].arguments, json!({"x":1,"y":2}));
        assert_eq!(reply.tool_calls()[1].id, "b");
        for invalid in [
            calls.replace(r#""id":"b""#, r#""id":"a""#),
            calls.replace(r#""type":"function""#, r#""type":null"#),
            calls.replace(r#""index":1"#, r#""index":2"#),
            calls.replace(r#""delta":{"#, r#""delta":{"refusal":"no","#),
            calls.replace(
                r#""finish_reason":"tool_calls""#,
                r#""finish_reason":"stop""#,
            ),
        ] {
            assert!(complete(&invalid).is_err(), "{invalid}");
        }
        let duplicate = proposal(r#""\u0078":2}"#);
        for id in ["a", "b"] {
            let invalid = duplicate.replace(&format!(r#""id":"{id}""#), r#""id":"bad id""#);
            assert!(complete(&invalid).is_err());
        }
        let progress = TEXT.replace(r#""stop""#, "null");
        let mut paid = Observation::default();
        let mut private = String::new();
        let rejected = decode(
            metered(),
            [progress.as_str(), duplicate.as_str(), USAGE, DONE],
            &mut paid,
            &mut private,
        );
        assert!(matches!(
            rejected,
            Ok(DecodedResponse::Rejected {
                call_count: 2,
                fault: ProposalFault::InvalidArguments,
            })
        ));
        assert_eq!(paid.reported_total(), Some(9));
        assert_eq!(private, "hé");
        drop(private);
        let mut fresh = Observation::default();
        let mut accepted = String::new();
        let result = decode(metered(), [TEXT, USAGE, DONE], &mut fresh, &mut accepted);
        assert!(matches!(result, Ok(DecodedResponse::Reply(_))));
        assert_eq!(accepted, "hé");
        assert!(chat(&[duplicate.as_str(), DONE].concat()).is_err());
        assert!(matches!(
            complete(&calls.replace("read", "write")),
            Ok(DecodedResponse::Rejected {
                call_count: 2,
                fault: ProposalFault::UnofferedFunction,
            })
        ));
    }

    #[test]
    fn conflicting_report_preserves_first_counts_and_flags_the_charge() {
        let second = USAGE
            .replace("10001", "20002")
            .replace(r#""total_tokens":9"#, r#""total_tokens":8"#);
        let mut obs = Observation::default();
        let result = decode(
            metered(),
            [TEXT, USAGE, &second, DONE],
            &mut obs,
            &mut String::new(),
        );
        assert!(result.is_err());
        assert_eq!(obs.reported_total(), Some(9));
        assert_eq!(obs.reported_charge.unwrap().pico, 10001);
        assert!(obs.invalid_usage && obs.invalid_charge);
    }

    #[test]
    fn late_failure_or_drop_keeps_the_send_observation_but_no_reply() {
        let prefix = [TEXT, USAGE, DONE].concat();
        let mut sink = |_: &str| Ok(());
        for split in [false, true] {
            let mut obs = Observation::default();
            let mut out = ModelOutput::new(&mut sink);
            let mut decoder = metered().decoder(&mut obs, &mut out).unwrap();
            let result = if split {
                decoder.push(prefix.as_bytes()).unwrap();
                decoder.push(b"data: late\n\n")
            } else {
                decoder.push(&[prefix.as_bytes(), b"\xff\n"].concat())
            };
            assert!(result.is_err());
            assert!(decoder.push(b"").is_err());
            assert!(decoder.finish().is_err());
            assert_eq!(obs.reported_total(), Some(9));
            assert_eq!(obs.reported_charge.unwrap().pico, 10001);
            assert!(metered().decoder(&mut obs, &mut out).is_err());
        }
        let mut obs = Observation::default();
        let mut out = ModelOutput::new(&mut sink);
        let mut decoder = metered().decoder(&mut obs, &mut out).unwrap();
        decoder.push(prefix.as_bytes()).unwrap();
        drop(decoder);
        assert_eq!(obs.reported_total(), Some(9));
        let mut reject = |_: &str| Err(Error::Limit("staging full"));
        let mut blocked = ModelOutput::new(&mut reject);
        let mut fresh = Observation::default();
        let mut decoder = metered().decoder(&mut fresh, &mut blocked).unwrap();
        assert!(decoder.push(prefix.as_bytes()).is_err());
        assert!(decoder.finish().is_err());
        assert!(blocked.check().is_err());
        let oversized = "x".repeat(aw_agent_core::limits::MAX_OUTPUT_BYTES + 1);
        assert!(chat(&prefix.replace("hé", &oversized)).is_err());
    }
}
