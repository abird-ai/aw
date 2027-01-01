//! A credential-free projection and one bounded response per physical send.
use super::stream::{Body, Decoder, End, MAX_WIRE_BYTES};
use crate::{
    config::{Dialect, Profile},
    metering::Outcome,
    Error, Result,
};
use aw_agent_core::{
    limits::bounded_json, ModelOutput, ModelReply, ModelRequest, OrderedMessages,
    ToolDeclarationEvidence,
};

pub use crate::metering::Observation;
pub use aw_agent_core::{
    response::{
        CallFault, CallLimits, CallSpec, CapturedReply, ModelResponse, RejectedProposal,
        ResponseSpec,
    },
    Finish, OutputSpec,
};

#[derive(Clone, Copy, Debug)]
pub struct TokenLimits {
    pub input: u64,
    pub output: u64,
}
#[derive(Clone, Copy, Debug)]
pub struct JsonLimits {
    pub raw_argument_bytes: usize,
    pub depth: usize,
}

/// Bind an independently encoded request to a single reader before dispatch.
pub struct ResponsePlan<'s> {
    spec: &'s ResponseSpec<'s>,
    decoder: Decoder,
    router: bool,
}
impl<'s> ResponsePlan<'s> {
    pub fn native(profile: &Profile, spec: &'s ResponseSpec<'_>) -> Result<Self> {
        profile.validate()?;
        let contract = profile.generation_contract(spec.model(), None)?;
        let tools = spec.calls().is_some();
        let tool_input = tools || spec.has_call_history();
        if !spec.output().is_text()
            || tool_input
                && (!profile.supports_tools()
                    || contract.capabilities.tools == Some(false)
                    || contract.requires_replay())
        {
            return Err(Error::Unavailable(
                "unsupported external response combination",
            ));
        }
        let adapter = profile.adapter();
        if let Some(schema) = spec.schema_value() {
            profile.check_schema_protocol(adapter.protocol)?;
            adapter.protocol.check_schema_assertions(schema)?;
            use aw_agent_core::provider::ToolInputLimit;
            let incompatible = match profile.schema_tool_limit() {
                ToolInputLimit::Unrestricted => false,
                ToolInputLimit::HistoryOnly => tools,
                ToolInputLimit::NoTools => tool_input,
            };
            if incompatible {
                return Err(Error::Unavailable("cannot combine schema and tools"));
            }
        }
        Ok(Self {
            spec,
            decoder: Decoder::new(
                adapter,
                profile,
                spec.model(),
                tools,
                spec.schema_value().is_some(),
            ),
            router: contract.dialect == Dialect::Openrouter,
        })
    }

    pub fn decoder<'io, 'out>(
        self,
        observation: &'io mut Observation,
        out: &'io mut ModelOutput<'out>,
    ) -> Result<ResponseDecoder<'io, 'out>>
    where
        's: 'io,
    {
        ResponseDecoder::start(self.decoder, self.router, Some(self.spec), observation, out)
    }
}

pub mod chat {
    use super::*;
    pub use crate::metering::{
        chat::{Aliases, UsageReport},
        Detail,
    };
    use aw_agent_core::{json::MAX_DEPTH, limits::MAX_OUTPUT_BYTES, tool::MAX_TOOL_ARGUMENT_BYTES};

    pub struct Completions {
        pub(in crate::provider) tokens: TokenLimits,
        pub(in crate::provider) aliases: Aliases,
        pub(in crate::provider) usage_validator: Option<fn(UsageReport<'_>) -> bool>,
        pub(in crate::provider) indexed: bool,
        pub(in crate::provider) json: JsonLimits,
        pub(in crate::provider) refusal: Option<usize>,
        pub(in crate::provider) forbidden: Vec<&'static str>,
    }
    impl Completions {
        pub fn metered(tokens: TokenLimits) -> Self {
            Self {
                tokens,
                aliases: Aliases::Recognize,
                usage_validator: None,
                indexed: false,
                json: JsonLimits {
                    depth: MAX_DEPTH,
                    raw_argument_bytes: MAX_TOOL_ARGUMENT_BYTES,
                },
                refusal: None,
                forbidden: Vec::new(),
            }
        }
        /// Select how to treat prompt_cache_hit_tokens and prompt_cache_miss_tokens.
        /// The default recognizes both and checks their consistency.
        pub fn usage_aliases(mut self, aliases: Aliases) -> Self {
            self.aliases = aliases;
            self
        }

        /// Set the additional check on the terminal usage report. Combine rules
        /// in one pure predicate; setting it again replaces the previous check.
        /// Runs at most once after mandatory usage checks, before EOF. Returning
        /// false invalidates usage and prevents both replies and proposal rejections.
        pub fn validate_usage(mut self, accept: fn(UsageReport<'_>) -> bool) -> Self {
            self.usage_validator = Some(accept);
            self
        }

        pub fn indexed_calls(mut self) -> Self {
            self.indexed = true;
            self
        }
        pub fn json_limits(mut self, limits: JsonLimits) -> Self {
            self.json = limits;
            self
        }
        pub fn filtered_refusal(mut self, max_chars: usize) -> Self {
            self.refusal = Some(max_chars);
            self
        }
        pub fn forbid_field(mut self, field: &'static str) -> Self {
            self.forbidden.push(field);
            self
        }

        pub fn bind<'s>(self, spec: &'s ResponseSpec<'_>) -> Result<ResponsePlan<'s>> {
            if !spec.output().is_text() {
                return Err(Error::Unavailable("Chat response requires text output"));
            }
            if !(1..=MAX_DEPTH).contains(&self.json.depth)
                || !(2..=MAX_TOOL_ARGUMENT_BYTES).contains(&self.json.raw_argument_bytes)
                || self.tokens.input == 0
                || self.tokens.output == 0
                || self
                    .refusal
                    .is_some_and(|n| !(1..=MAX_OUTPUT_BYTES / 4).contains(&n))
                || self.forbidden.iter().any(|field| field.is_empty())
            {
                return Err(Error::Limit("invalid metered Chat limits"));
            }
            let decoder = super::super::decode::OpenAiDecoder::bound(spec, self);
            Ok(ResponsePlan {
                spec,
                decoder: Decoder::Chat(decoder),
                router: false,
            })
        }
    }
}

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
        ResponseDecoder::start(self.decoder, self.router, None, observation, out)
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

impl TryFrom<ModelResponse> for DecodedResponse {
    type Error = Error;
    fn try_from(value: ModelResponse) -> Result<Self> {
        Ok(match value {
            ModelResponse::Reply(r) => Self::Reply(r),
            ModelResponse::Rejected(r) => Self::Rejected {
                call_count: r.call_count(),
                fault: match r.fault() {
                    CallFault::InvalidArguments => ProposalFault::InvalidArguments,
                    CallFault::UnofferedFunction => ProposalFault::UnofferedFunction,
                    _ => return Err(Error::Protocol("unsupported rejection evidence")),
                },
            },
        })
    }
}

/// Consumes bounded bytes synchronously. Drop on cancellation or transport
/// error: already observed usage survives, but no reply is released.
#[must_use]
pub struct ResponseDecoder<'a, 'out> {
    body: Option<Body>,
    spec: Option<&'a ResponseSpec<'a>>,
    remaining: usize,
    observation: &'a mut Observation,
    out: &'a mut ModelOutput<'out>,
    outcome: Outcome,
}

impl<'a, 'out> ResponseDecoder<'a, 'out> {
    fn start(
        decoder: Decoder,
        router: bool,
        spec: Option<&'a ResponseSpec<'a>>,
        observation: &'a mut Observation,
        out: &'a mut ModelOutput<'out>,
    ) -> Result<Self> {
        out.check()?;
        if *observation != Observation::default() {
            return Err(Error::Conflict("response needs a fresh observation"));
        }
        if spec.is_some_and(|s| s.output() != out.output_spec()) {
            return Err(Error::Conflict("response writer spec mismatch"));
        }
        observation.router = router;
        if spec.is_none() {
            observation.usage.input_images = Some(0);
        }
        let remaining = spec.map_or(usize::MAX, ResponseSpec::output_bytes);
        Ok(Self {
            body: Some(Body::new(decoder, End::Eof)),
            spec,
            observation,
            out,
            remaining,
            outcome: Outcome::Unconfirmed,
        })
    }
    /// Supply one borrowed chunk (or the entire body). Any failure is fatal.
    pub fn push(&mut self, chunk: &[u8]) -> Result<()> {
        let body = self
            .body
            .as_mut()
            .ok_or(Error::Protocol("response already rejected"))?;
        let result = body.push(chunk, Some(self.observation), None, &mut |s| {
            self.remaining = self
                .remaining
                .checked_sub(s.len())
                .ok_or(Error::Limit("response spec output bytes"))?;
            self.out.text(s)
        });
        if result.is_err() {
            self.body = None;
        }
        result.map(|_| ())
    }

    /// Call only upon clean transport EOF, never on timeout or a lost stream.
    pub fn finish(self) -> Result<DecodedResponse> {
        self.finish_model()?.try_into()
    }

    /// Consume the response exactly once, after clean transport EOF.
    pub fn finish_model(mut self) -> Result<ModelResponse> {
        let body = self
            .body
            .take()
            .ok_or(Error::Protocol("response already rejected"))?;
        let response = body.finish(
            Some(self.observation),
            &mut |s| {
                self.remaining = self
                    .remaining
                    .checked_sub(s.len())
                    .ok_or(Error::Limit("response spec output bytes"))?;
                self.out.text(s)
            },
            self.spec,
        )?;
        if let (Some(spec), ModelResponse::Reply(reply)) = (self.spec, &response) {
            if let Finish::Calls(batch) = reply.finish() {
                spec.calls()
                    .ok_or(Error::Protocol("no tools offered"))?
                    .check(batch)?;
            }
        }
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

    #[test]
    fn bound_calls_preserve_original_indexes_and_independent_evidence() -> Result<()> {
        use super::{
            chat, CallFault, CallLimits, JsonLimits, ModelResponse, OutputSpec, ResponseSpec,
            TokenLimits,
        };
        let spec = ResponseSpec::new("m", OutputSpec::default())?
            .with_calls(["read"], ["old"])?
            .limit_calls(CallLimits {
                max_calls: 2,
                max_argument_bytes: 16,
            })?;
        let parse = |body: &str, obs: &mut Observation| {
            let plan = chat::Completions::metered(TokenLimits {
                input: 7,
                output: 2,
            })
            .indexed_calls()
            .validate_usage(|u| {
                u.cached_input().valid_if_present() && u.reasoning().valid_if_present()
            })
            .filtered_refusal(4)
            .forbid_field("rejected_tools")
            .forbid_field("private_trace")
            .json_limits(JsonLimits {
                raw_argument_bytes: 16,
                depth: 12,
            })
            .bind(&spec)?;
            let mut stage = spec.stage();
            let mut d = plan.decoder(obs, stage.writer())?;
            for chunk in body.as_bytes().chunks(3) {
                d.push(chunk)?;
            }
            let result = d.finish_model();
            stage.finish(result)
        };
        let event = |calls: Value, reason: Value| {
            format!(
                "data: {}\r\n\r\n",
                json!({
                    "id":"r","model":"m","choices":[{"index":0,"delta":{"tool_calls":calls},"finish_reason":reason}]
                })
            )
        };
        let first = event(
            json!([
                {"index":0,"type":"function","id":"a","function":{"name":"re","arguments":"{"}},
                {"index":1,"type":"function","id":"b","function":{"name":"read","arguments":"{}"}}
            ]),
            Value::Null,
        );
        let last = event(
            json!([{"index":0,"id":"x","function":{"name":"ad","arguments":"}"}}]),
            json!("tool_calls"),
        );
        let good = format!("{first}{last}{USAGE}{DONE}");
        let ModelResponse::Reply(reply) = parse(&good, &mut Observation::default())? else {
            panic!()
        };
        assert_eq!(reply.reply().tool_calls()[0].id, "ax");

        // A known proposal fault cannot qualify for correction on invalid usage.
        let rejected = good
            .replace(r#""b""#, r#""old""#)
            .replace(r#"{"reasoning_tokens":1}"#, "null");
        let mut obs = Observation::default();
        assert!(parse(&rejected, &mut obs).is_err());
        assert!(obs.invalid_usage);
        assert_eq!(obs.reported_total(), Some(9));

        for (body, expected) in [
            (good.replace("\"b\"", "\"old\""), CallFault::InvalidId),
            (good.replace("\"b\"", "\"ax\""), CallFault::InvalidId),
            (good.replace("\"b\"", "\"bad id\""), CallFault::InvalidId),
            (
                good.replace("\"read\"", "\"other\""),
                CallFault::UnofferedFunction,
            ),
            (
                good.replace("\"{}\"", "\"                 {}\""),
                CallFault::InvalidArguments,
            ),
            (
                // Short on the wire; compact JSON expands this number.
                good.replace("\"{}\"", r#""{\"x\":1e10}""#),
                CallFault::InvalidArguments,
            ),
            (
                good.replace("\"{}\"", "\"[]\""),
                CallFault::InvalidArguments,
            ),
            (
                format!(
                    "{}{}",
                    event(json!([{"index":2,"type":"function"}]), Value::Null),
                    good
                ),
                CallFault::TooManyCalls,
            ),
        ] {
            let mut obs = Observation::default();
            let ModelResponse::Rejected(fault) = parse(&body, &mut obs)? else {
                panic!()
            };
            assert_eq!(fault.fault(), expected);
            assert_eq!(obs.reported_total(), Some(9));
            assert!(parse(&format!("{body}data: "), &mut Observation::default()).is_err());
        }
        for body in [
            good.replace("\"index\":1", "\"index\":3"),
            good.replace("\"index\":1", "\"index\":128"),
            good.replace("\"id\":\"x\"", "\"id\":null"),
            good.replace("\"delta\":", "\"choices\":[],\"delta\":"),
            good.replace("\"type\":\"function\"", "\"extra\":null"),
            good.replace("\"model\":", "\"rejected_tools\":null,\"model\":"),
        ] {
            assert!(parse(&body, &mut Observation::default()).is_err());
        }
        let mut obs = Observation::default();
        assert!(parse(
            &format!("{first}{last}{}bad\n", USAGE.replace(":7", ":8")),
            &mut obs
        )
        .is_err());
        assert!(obs.token_overrun());
        let refusal = format!(
            "{}{}{}",
            TEXT.replace("\"content\":\"hé\"", "\"refusal\":\"no\"")
                .replace("stop", "content_filter"),
            USAGE,
            DONE
        );
        let ModelResponse::Reply(r) = parse(&refusal, &mut Observation::default())? else {
            panic!()
        };
        assert_eq!(r.reply().refusal_text(), Some("no"));
        assert!(!serde_json::to_string(r.reply()).unwrap().contains("\"no\""));
        assert!(parse(
            &refusal.replace("\"no\"", "\"     \""),
            &mut Observation::default()
        )
        .is_err());
        Ok(())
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
    fn metered_details_keep_canonical_presence_separate_from_aliases() -> Result<()> {
        use crate::codec::{
            chat::{Aliases, Completions, Detail},
            OutputSpec, ResponseSpec, TokenLimits,
        };

        let spec = ResponseSpec::new("m", OutputSpec::default())?;
        let policy = || {
            Completions::metered(TokenLimits {
                input: 7,
                output: 2,
            })
        };
        let read = |policy: Completions, mut usage: Value| -> Result<Observation> {
            usage["prompt_tokens"] = json!(7);
            usage["completion_tokens"] = json!(2);
            usage["total_tokens"] = json!(9);
            let event = json!({"id":"r","model":"m","choices":[],"usage":usage});
            let mut obs = Observation::default();
            let mut stage = spec.stage();
            let mut decoder = policy.bind(&spec)?.decoder(&mut obs, stage.writer())?;
            decoder.push(TEXT.as_bytes())?;
            decoder.push(format!("data: {event}\n\n").as_bytes())?;
            decoder.push(DONE.as_bytes())?;
            decoder.finish_model()?;
            Ok(obs)
        };

        let strict = || {
            policy().usage_aliases(Aliases::Ignore).validate_usage(|u| {
                u.cached_input().valid_if_present() && u.reasoning().valid_if_present()
            })
        };
        let alternate = json!({"prompt_cache_hit_tokens":4, "prompt_cache_miss_tokens":3});
        let obs = read(strict(), alternate.clone())?;
        assert_eq!((obs.usage.cache_read, obs.usage.cache_misses), (None, None));
        let recognized = policy().validate_usage(|u| {
            u.cached_input() == Detail::Absent && u.breakdown.cache_read == Some(4)
        });
        read(recognized, alternate)?;

        let zero = json!({
            "prompt_tokens_details":{"cached_tokens":0},
            "completion_tokens_details":{"reasoning_tokens":1},
            "prompt_cache_hit_tokens":4
        });
        let obs = read(strict(), zero)?;
        assert_eq!(
            (obs.usage.cache_read, obs.usage.reasoning),
            (Some(0), Some(1))
        );

        let incomplete = json!({"prompt_tokens_details":null,"completion_tokens_details":{}});
        let inspect = policy().validate_usage(|u| {
            u.cached_input() == Detail::Null && u.reasoning() == Detail::Incomplete
        });
        read(inspect, incomplete.clone())?;
        assert!(read(strict(), incomplete).is_err());
        let missing = json!({"prompt_tokens_details":{}, "prompt_cache_hit_tokens":4});
        assert!(read(strict(), missing).is_err());
        let reject = policy().usage_aliases(Aliases::Reject);
        assert!(read(reject, json!({"prompt_cache_miss_tokens":null})).is_err());
        let mandatory = policy().validate_usage(|_| panic!("invalid report reached consumer"));
        let excessive = json!({"prompt_tokens_details":{"cached_tokens":8}});
        assert!(read(mandatory, excessive).is_err());
        Ok(())
    }

    #[test]
    fn native_terminations_need_no_chat_evidence() {
        let mut text_only = Profile::for_endpoint(ProviderKind::Openai, "https://test.invalid/v1");
        text_only.capabilities.tools = Some(false);
        let previous = super::ResponseSpec::new("m", Default::default())
            .unwrap()
            .with_calls([], ["old"])
            .unwrap();
        assert!(super::ResponsePlan::native(&text_only, &previous).is_err());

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

            // Independently encoded request, same native reader and terminal.
            let history = [Message::text(1, Role::User, "go")];
            let spec = ModelRequest::new("m", &history, &[])
                .response_spec()
                .unwrap()
                .limit_output(2)
                .unwrap();
            let plan = super::ResponsePlan::native(&profile, &spec).unwrap();
            let mut staged = spec.stage();
            let mut observation = Observation::default();
            let mut decoder = plan.decoder(&mut observation, staged.writer()).unwrap();
            decoder.push(body.as_bytes()).unwrap();
            let terminal = decoder.finish_model();
            let super::ModelResponse::Reply(reply) = staged.finish(terminal).unwrap() else {
                panic!()
            };
            assert!(matches!(
                reply.answer().unwrap().parts().next(),
                Some(aw_agent_core::Part::Text("ok"))
            ));
            assert_eq!(observation.reported_total(), None);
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
