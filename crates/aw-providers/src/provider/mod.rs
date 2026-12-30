//! Real HTTP adapters. No model discovery, auth refresh, redirects or retries.
mod anthropic;
mod chat;
pub mod compaction;
mod continuation;
pub mod decode;
mod funding;
mod reset;

pub use funding::{FundingObservation, FundingReply};

// Only an original, direct inference connection refusal can attest no
// request bytes. Never classify stream errors, TLS failures or timeouts by text.
fn dispatch_error(error: reqwest::Error, private_round: bool) -> Error {
    use std::error::Error as _;
    if !private_round && error.is_connect() && !error.is_timeout() {
        let mut cause = error.source();
        while let Some(err) = cause {
            if err
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::ConnectionRefused)
            {
                return Error::BeforeDispatch("provider connection refused");
            }
            cause = err.source();
        }
    }
    crate::transport(error)
}

fn limit_kind(body: &[u8]) -> Option<ProviderLimit> {
    #[derive(serde::Deserialize)]
    struct Envelope<'a> {
        #[serde(borrow)]
        error: &'a serde_json::value::RawValue,
    }
    #[derive(serde::Deserialize)]
    struct Fields<'a> {
        code: Option<&'a str>,
        r#type: Option<&'a str>,
    }
    fn reason(value: &str) -> Option<ProviderLimit> {
        match value {
            "insufficient_quota" | "billing_hard_limit_reached" | "usage_limit_reached" => {
                Some(ProviderLimit::Quota)
            }
            "insufficient_credits" | "insufficient_balance" | "credit_balance_too_low" => {
                Some(ProviderLimit::Credit)
            }
            "rate_limit_exceeded" | "rate_limit_error" => Some(ProviderLimit::Rate),
            _ => None,
        }
    }
    let Envelope { error } = serde_json::from_slice(body).ok()?;
    // Derived structs also accept positional arrays. Only named fields
    // in objects are evidence; keep duplicate-key rejection at both levels.
    if !body.trim_ascii_start().starts_with(b"{") || !error.get().starts_with('{') {
        return None;
    }
    let error: Fields<'_> = serde_json::from_str(error.get()).ok()?;
    // A second discriminator must agree or be a known companion field.
    // Unknown or contradictory codes cannot authorize a transient retry.
    let Some(code) = error.code else {
        return reason(error.r#type?);
    };
    let limit = reason(code)?;
    match (limit, error.r#type) {
        (_, None)
        | (ProviderLimit::Rate, Some("tokens" | "requests"))
        | (ProviderLimit::Credit | ProviderLimit::Quota, Some("invalid_request_error")) => {
            Some(limit)
        }
        (_, Some(kind)) => (reason(kind)? == limit).then_some(limit),
    }
}

async fn http_failure(mut response: reqwest::Response, profile: &Profile) -> Error {
    let status = response.status().as_u16();
    let now = std::time::SystemTime::now();
    let wait = reset::not_before(profile, status, response.headers(), now);
    if matches!(status, 400 | 402 | 429)
        && matches!(
            profile.kind.protocol(),
            Protocol::Chat | Protocol::Responses | Protocol::Messages
        )
    {
        // Error text is untrusted and can contain request data. Recognize
        // only bounded, complete machine-readable codes; otherwise hold.
        let limit = tokio::time::timeout(Duration::from_millis(500), async {
            const MAX: usize = 16 * 1024;
            let mut body = Zeroizing::new(Vec::new());
            while let Some(chunk) = response.chunk().await.ok()? {
                if chunk.len() > MAX - body.len() {
                    return None;
                }
                body.extend_from_slice(&chunk);
            }
            limit_kind(&body)
        })
        .await;
        if let Ok(Some(limit)) = limit {
            return Error::http_with_limit(status, limit, wait);
        }
    }
    Error::http_with_retry_after(status, wait)
}

pub mod framing;
mod gemini;
#[cfg(feature = "prompt-image")]
mod media;
mod stream;

use crate::{
    catalog::AdmittedRequest,
    config::{
        Adapter, Dialect, GenerationOptions, ModelContract, Profile, Protocol, RequestOptions,
        ToolSupport,
    },
    Error, Message, Result,
};
use continuation::Continuation;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{borrow::Cow, io::Read, time::Duration};
use zeroize::Zeroizing;

pub use aw_agent_core::provider::{CompletionFuture, DeltaSink, ModelFuture, ModelReply, Provider};
use aw_agent_core::{
    error::ProviderLimit,
    provider::{missing_tool_continuation, ToolInputLimit},
    InvocationContext, Role, ToolSpec, TurnOptions,
};

pub struct HttpProvider {
    client: reqwest::Client,
    profile: Profile,
    adapter: Adapter,
    meter: Option<crate::metering::Meter>,
    credential: Option<Zeroizing<String>>,
    // Pins the selected environment credential for this provider object's
    // lifetime. A changed secret value cannot silently change billing/custody
    // mid-session or across a streamed tool-use continuation.
    pinned_env_credential: tokio::sync::OnceCell<[u8; 32]>,
    idle_timeout: Duration,
}

/// Only the original projected message may carry this Turn's native fields.
struct UserParts {
    message_id: u64,
    entry: Value,
}

fn take_user_message(parts: &mut Option<UserParts>, message: &Message) -> Option<Value> {
    parts
        .take_if(|input| input.message_id == message.id)
        .map(|input| input.entry)
}

impl HttpProvider {
    pub fn with_meter(mut self, meter: crate::metering::Meter) -> Self {
        self.meter = Some(meter);
        self
    }

    /// Construct at first admitted request, not while displaying --help/profiles.
    pub fn new(profile: Profile, idle_timeout: Duration) -> Result<Self> {
        Self::build(profile, None, idle_timeout)
    }

    /// Backwards-compatible name. The selected adapter determines the header.
    pub fn new_with_bearer(
        profile: Profile,
        bearer: Zeroizing<String>,
        idle_timeout: Duration,
    ) -> Result<Self> {
        Self::new_with_credential(profile, bearer, idle_timeout)
    }

    /// In-memory server credential; never put the value in profile metadata.
    pub fn new_with_credential(
        profile: Profile,
        credential: Zeroizing<String>,
        idle_timeout: Duration,
    ) -> Result<Self> {
        if profile.api_key_env.is_some() || profile.api_key_id.is_some() {
            return Err(Error::Config(
                "explicit provider credential cannot be combined with a profile key".into(),
            ));
        }
        if credential.trim().is_empty() || credential.contains(['\r', '\n']) {
            return Err(Error::Config(
                "selected server credential is empty or invalid".into(),
            ));
        }
        Self::build(profile, Some(credential), idle_timeout)
    }

    fn build(
        profile: Profile,
        credential: Option<Zeroizing<String>>,
        idle_timeout: Duration,
    ) -> Result<Self> {
        profile.validate()?;
        let mut builder = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(10))
            .no_proxy()
            .user_agent(concat!("aw/", env!("CARGO_PKG_VERSION")));
        if let Some(path) = &profile.ca_file {
            let file = std::fs::File::open(path)?;
            let mut bytes = Vec::new();
            file.take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
            if bytes.len() > 1024 * 1024 {
                return Err(Error::Limit("CA file exceeds 1 MiB"));
            }
            let cert = reqwest::Certificate::from_pem(&bytes)
                .map_err(|_| Error::Config("invalid PEM certificate".into()))?;
            builder = builder.add_root_certificate(cert);
        }
        let client = builder.build().map_err(crate::transport)?;
        Ok(Self {
            client,
            adapter: profile.adapter(),
            meter: None,
            profile,
            credential,
            pinned_env_credential: tokio::sync::OnceCell::new(),
            idle_timeout,
        })
    }

    async fn selected_key(&self) -> Result<Option<Zeroizing<String>>> {
        if let Some(name) = &self.profile.api_key_env {
            return self.selected_env_credential(name).await.map(Some);
        }
        self.profile
            .api_key_id
            .as_ref()
            .map(|k| k.resolve(&self.profile))
            .transpose()
    }

    async fn selected_env_credential(&self, name: &str) -> Result<Zeroizing<String>> {
        let key = Zeroizing::new(std::env::var(name).map_err(|_| {
            Error::Config(format!(
                "set the environment variable {name} before sending"
            ))
        })?);
        if key.trim().is_empty() || key.contains('\r') || key.contains('\n') {
            return Err(Error::Config("selected API key is empty or invalid".into()));
        }
        let digest: [u8; 32] = Sha256::digest(key.as_bytes()).into();
        let original = self
            .pinned_env_credential
            .get_or_init(|| async { digest })
            .await;
        if original != &digest {
            return Err(Error::Denied(
                "provider credential changed since this Agent was initialized; start a new provider context",
            ));
        }
        Ok(key)
    }

    pub fn body(&self, messages: &[Message], model: &str) -> Value {
        // A diagnostic preview must not expose a live private continuation.
        if messages.iter().any(|m| m.provider_context.is_some()) {
            return Value::Null;
        }
        self.request_body(messages, model, &[], None, None)
            .unwrap_or(Value::Null)
    }

    fn request_body(
        &self,
        messages: &[Message],
        model: &str,
        tools: &[ToolSpec],
        parts: Option<UserParts>,
        continuation: Option<&Continuation>,
    ) -> Result<Value> {
        let contract = self.profile.validate_generation(model, messages, tools)?;
        self.profile
            .encode_body(contract, messages, model, tools, parts, continuation)
    }
}

impl Profile {
    fn responses_body(
        &self,
        contract: ModelContract,
        messages: &[Message],
        model: &str,
        mut parts: Option<UserParts>,
        continuation: Option<&Continuation>,
    ) -> Result<Value> {
        let mut input = Vec::new();
        let mut instructions = Vec::new();
        for (index, message) in messages.iter().enumerate() {
            if message.role == Role::System
                && !matches!(
                    contract.dialect,
                    Dialect::ResponsesInput | Dialect::Openrouter
                )
            {
                if !message.content.is_empty() {
                    instructions.push(message.content.as_str());
                }
                continue;
            }
            if message.role == Role::Tool {
                input.push(json!({
                    "type": "function_call_output",
                    "call_id": message.tool_call_id,
                    "output": message.content,
                }));
                continue;
            }
            if let Some(private) = Continuation::replay(continuation, index, message)? {
                let items: Vec<Value> = serde_json::from_str(private)
                    .map_err(|_| Error::Protocol("invalid Responses continuation"))?;
                if items.iter().any(|item| {
                    item["type"] != "reasoning" || !item["encrypted_content"].is_string()
                }) {
                    return Err(Error::Protocol("invalid Responses reasoning item"));
                }
                input.extend(items);
            }
            if !message.content.is_empty() || message.tool_calls.is_empty() {
                input.push(
                    take_user_message(&mut parts, message)
                        .unwrap_or_else(|| json!({"role":message.role,"content":message.content})),
                );
            }
            for call in &message.tool_calls {
                input.push(json!({
                    "type": "function_call",
                    "call_id": call.id,
                    "name": call.name,
                    "arguments": call.arguments.to_string(),
                }));
            }
        }
        let mut body = json!({
            "model": model,
            "stream": true,
            "store": false,
        });
        body["input"] = Value::Array(input);
        if !instructions.is_empty() {
            body["instructions"] = json!(instructions.join("\n\n"));
        }
        if let Some(n) = contract.max_tokens {
            body["max_output_tokens"] = json!(n);
        }
        if let Some(GenerationOptions::Responses { verbosity }) = contract.options {
            body["text"] = json!({"verbosity": verbosity});
        }
        if let Some(effort) = contract.wire_effort() {
            body["reasoning"] = json!({"effort": effort.api_value()});
        }
        if let Some(t) = contract.temperature {
            body["temperature"] = json!(t);
        }
        Ok(body)
    }

    fn encode_body(
        &self,
        contract: ModelContract,
        messages: &[Message],
        model: &str,
        tools: &[ToolSpec],
        parts: Option<UserParts>,
        continuation: Option<&Continuation>,
    ) -> Result<Value> {
        let protocol = contract.protocol;
        let mut body = match protocol {
            Protocol::Gemini => {
                return gemini::body_with_parts(
                    self,
                    contract,
                    messages,
                    model,
                    tools,
                    parts,
                    continuation,
                )
            }
            Protocol::Messages => {
                return anthropic::body_with_parts(
                    self,
                    contract,
                    messages,
                    model,
                    tools,
                    parts,
                    continuation,
                )
            }
            Protocol::Responses => {
                self.responses_body(contract, messages, model, parts, continuation)?
            }
            Protocol::Chat | Protocol::Ollama => {
                chat::body(self, contract, messages, model, parts, continuation)?
            }
        };
        if !tools.is_empty() {
            let responses = matches!(protocol, Protocol::Responses);
            if responses
                && (self.oauth_connector.is_some()
                    || contract.dialect == Dialect::EncryptedResponses)
            {
                // store:false needs the encrypted item to continue a reasoning tool round.
                body["include"] = json!(["reasoning.encrypted_content"]);
            }
            let definitions = tools.iter().map(|tool| {
                let mut function = json!({
                    "name": tool.name, "description": tool.description, "parameters": tool.parameters,
                });
                if responses {
                    function["type"] = json!("function");
                    function["strict"] = json!(false);
                    function
                } else {
                    json!({"type":"function","function":function})
                }
            }).collect::<Vec<_>>();
            if responses && self.oauth_connector.is_some() {
                // Subscription routing requires an additional_tools developer item.
                let input = body["input"]
                    .as_array_mut()
                    .ok_or(Error::Protocol("Responses request input is not an array"))?;
                input.insert(
                    0,
                    json!({"type":"additional_tools","role":"developer","tools":definitions}),
                );
            } else {
                body["tools"] = Value::Array(definitions);
            }
        }
        Ok(body)
    }
}

impl HttpProvider {
    async fn execute(
        &self,
        messages: &[Message],
        model: &str,
        tools: &[ToolSpec],
        sink: &mut DeltaSink<'_>,
        turn: Option<(&InvocationContext, &TurnOptions)>,
        admitted: Option<aw_agent_core::provider::AdmittedInvocation<'_>>,
    ) -> Result<ModelReply> {
        aw_agent_core::validate_messages(messages)?;
        let contract = self
            .profile
            .validate_invocation(model, messages, tools, turn)?;
        let output_schema = turn.and_then(|(_, options)| options.output_schema());
        #[cfg(feature = "prompt-image")]
        let parts = match turn {
            Some((context, options)) if options.has_input_parts() => Some(media::user_parts(
                self.adapter,
                messages,
                context.turn_id,
                options,
            )?),
            _ => None,
        };
        #[cfg(not(feature = "prompt-image"))]
        let parts = None;
        let protocol = self.adapter.protocol;
        let session = admitted
            .as_ref()
            .and_then(|a| a.compaction_window())
            .map(compaction::ResponsesSession::from_window)
            .transpose()?;
        let continuation = if session.is_none()
            && (matches!(protocol, Protocol::Ollama | Protocol::Responses)
                || self.adapter.dialect.reasoning_content()
                || (matches!(protocol, Protocol::Messages | Protocol::Gemini)
                    && (parts.is_some()
                        || turn.is_some_and(|(_, options)| options.generation.is_some()))))
            && (!tools.is_empty() || messages.iter().any(|m| m.provider_context.is_some()))
        {
            Some(Continuation::new(
                &self.profile,
                model,
                contract,
                turn,
                messages,
            )?)
        } else {
            None
        };
        let vision = turn.is_some_and(|(_, options)| options.has_image());
        let agent = messages
            .iter()
            .any(|m| matches!(m.role, Role::Assistant | Role::Tool));
        let (mut round, mut body) = if let Some(session) = &session {
            let (round, body) = session.prepare(admitted.as_ref(), turn, model, messages, tools)?;
            (Some(round), body)
        } else {
            (
                None,
                self.profile.encode_body(
                    contract,
                    messages,
                    model,
                    tools,
                    parts,
                    continuation.as_ref(),
                )?,
            )
        };
        if let Some(schema) = output_schema {
            match protocol {
                Protocol::Responses => {
                    body["text"]["format"] =
                        json!({"type":"json_schema","name":"answer","strict":true,"schema":schema})
                }
                Protocol::Chat => {
                    body["response_format"] = json!({
                        "type":"json_schema","json_schema":{"name":"answer","strict":true,"schema":schema}
                    })
                }
                Protocol::Messages => {
                    body["output_config"]["format"] = json!({"type":"json_schema","schema":schema})
                }
                Protocol::Gemini => {
                    body["generationConfig"]["responseMimeType"] = "application/json".into();
                    body["generationConfig"]["responseJsonSchema"] = schema.clone();
                }
                Protocol::Ollama => body["format"] = schema.clone(),
            }
        }
        let request = self
            .client
            .post(self.profile.inference_endpoint(model)?)
            .json(&body);
        if let Some(round) = &mut round {
            round.retain_input(&mut body);
        }
        drop(body);
        let request = self.adapter.inference_headers(request, agent, vision)?;
        let selected = self.selected_key().await?;
        let key = selected
            .as_ref()
            .or(self.credential.as_ref())
            .map(|k| k.as_str());
        if let Some(request) = turn.and_then(|(_, options)| AdmittedRequest::from_turn(options)) {
            request.check_dispatch(key)?;
        }
        let request = self.adapter.authorize_http(request, key)?;
        if let Some(invocation) = admitted {
            invocation.revalidate()?;
        }
        if let Some(round) = &mut round {
            round.dispatch()?;
        }
        let mut attempt = self
            .meter
            .as_ref()
            .map(|meter| meter.begin(&self.profile, model, turn, key));
        drop(selected);
        let response = request
            .send()
            .await
            .map_err(|e| dispatch_error(e, round.is_some()))?;
        if !response.status().is_success() {
            return Err(http_failure(response, &self.profile).await);
        }
        let mut reply = stream::Decoder::new(
            self.adapter,
            &self.profile,
            model,
            !tools.is_empty(),
            output_schema.is_some(),
        )
        .read(
            response,
            self.idle_timeout,
            attempt.as_mut().map(|a| a.observation()),
            round.as_mut().map(|r| &mut r.capture),
            sink,
        )
        .await?;
        if let Some(attempt) = &mut attempt {
            attempt.terminal(&reply.meta.usage);
        }
        if let Some(round) = round {
            round.finish(messages, &mut reply)?;
        }
        if let Some(scope) = continuation {
            scope.bind(&mut reply)?;
        }
        Ok(reply)
    }
}

fn chat_post_digest(domain: &[u8], endpoint: &reqwest::Url, mut body: Value) -> Option<[u8; 32]> {
    // Independent of serde_json's preserve_order feature; keep message order.
    body.sort_all_objects();
    let mut hash = Sha256::new();
    hash.update(domain);
    serde_json::to_writer(&mut hash, &("POST", endpoint.as_str(), body)).ok()?;
    Some(hash.finalize().into())
}

// Public wire shape only. The Agent and Store bind native registrations,
// disclosure grants, execution limits and the original settled effects.
fn public_tool_round(messages: &[Message], tools: &[ToolSpec]) -> Option<()> {
    use aw_agent_core::{tool::MAX_TOOL_CALLS_PER_ROUND, ToolDeclarationEvidence, ToolEffect};

    for (i, tool) in tools.iter().enumerate() {
        if ToolEffect::checkpoint_file(&tool.name).as_ref() != Some(&tool.effect)
            || !tool.parameters.is_object()
            || tools[..i].iter().any(|t| t.name == tool.name)
        {
            return None;
        }
    }
    ToolDeclarationEvidence::from_specs(tools).ok()?;

    let mut history = messages.iter().peekable();
    history.next_if(|m| m.role == Role::System);
    history.next_if(|m| m.role == Role::User)?;
    let mut ids = std::collections::BTreeSet::new();
    while let Some(assistant) = history.next() {
        let calls = &assistant.tool_calls;
        if assistant.role != Role::Assistant || calls.len() > MAX_TOOL_CALLS_PER_ROUND {
            return None;
        }
        if calls.is_empty() {
            // A completed prior Turn. The current Turn must have its own batch.
            ids.clear();
            history.next_if(|m| m.role == Role::User)?;
            continue;
        }
        // validate_messages pairs IDs within each batch, but Ollama sends
        // names instead of IDs. Require the original order even for repeats.
        for call in calls {
            let result = history.next()?;
            if !ids.insert(&call.id)
                || !tools.iter().any(|t| t.name == call.name)
                || result.role != Role::Tool
                || result.tool_call_id.as_ref() != Some(&call.id)
                || result.name.as_ref() != Some(&call.name)
            {
                return None;
            }
        }
        // At a complete batch boundary only. The Store proves custody.
        history.next_if(|m| m.role == Role::User);
    }
    (!ids.is_empty()).then_some(())
}

impl Profile {
    fn chat_retry_projection(&self, model: &str, messages: &[Message]) -> Option<[u8; 32]> {
        if !ToolInputLimit::NoTools.accepts(messages, &[]) {
            return None;
        }
        self.project_chat_post(model, messages, &[])
    }

    fn round_retry_projection(
        &self,
        model: &str,
        messages: &[Message],
        tools: &[ToolSpec],
    ) -> Option<[u8; 32]> {
        // Only model selection and the qualified root may vary. An omitted
        // dialect selects the endpoint default. Fail closed on new settings.
        let mut stock = Self::for_endpoint(self.kind, &self.base_url);
        stock.model.clone_from(&self.model);
        stock.models.clone_from(&self.models);
        if self.dialect.is_none() {
            stock.dialect = None;
        }
        if self != &stock || tools.is_empty() {
            return None;
        }
        self.project_chat_post(model, messages, tools)
    }

    fn project_chat_post(
        &self,
        model: &str,
        messages: &[Message],
        tools: &[ToolSpec],
    ) -> Option<[u8; 32]> {
        use crate::config::{CredentialHeader, Preset, RequestHeaders};

        let adapter = self.adapter();
        let domain: &[u8] = match adapter.protocol {
            Protocol::Ollama if adapter == Preset::named("ollama")?.adapter() => {
                b"aw-ollama-chat-v1\0"
            }
            Protocol::Chat | Protocol::Messages => {
                // Match the exact credential-free root, not an account name or
                // a compatible dialect on an arbitrary gateway.
                let preset = self.preset()?;
                if adapter != preset.adapter() || preset.api_key_env.is_some() {
                    return None;
                }
                match preset.name {
                    "llama" | "llamacpp" => b"aw-llamacpp-chat-v1\0",
                    "ollama-chat" => b"aw-ollama-openai-chat-v1\0",
                    "zerogravity" if tools.is_empty() => b"aw-zerogravity-chat-v1\0",
                    // Messages keeps opaque block order on every Tool response.
                    "ollama-anthropic" if tools.is_empty() => {
                        b"aw-ollama-messages-v1\0anthropic-version:2023-06-01\0"
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        if adapter.endpoint.headers != RequestHeaders::Standard
            || adapter.endpoint.credential != CredentialHeader::Bearer
            || self.api_key_env.is_some()
            || self.api_key_id.is_some()
            || self.oauth_connector.is_some()
            || self.ca_file.is_some()
            || messages.iter().any(|m| {
                m.provider_context.is_some()
                    || (m.role != Role::Tool && m.name.is_some())
                    || m.content.contains("[attachment ")
            })
        {
            return None;
        }
        aw_agent_core::validate_messages(messages).ok()?;
        if !tools.is_empty() {
            public_tool_round(messages, tools)?;
        }
        let contract = self.validate_generation(model, messages, tools).ok()?;
        // With no private fields, Ollama's live continuation adds nothing.
        let body = self
            .encode_body(contract, messages, model, tools, None, None)
            .ok()?;
        chat_post_digest(domain, &self.inference_endpoint(model).ok()?, body)
    }

    /// Check actual model restrictions before reading a credential or refreshing OAuth.
    pub fn validate_generation(
        &self,
        model: &str,
        messages: &[Message],
        tools: &[ToolSpec],
    ) -> Result<ModelContract> {
        self.validate_invocation(model, messages, tools, None)
    }

    fn schema_tool_limit(&self) -> ToolInputLimit {
        let adapter = self.adapter();
        if adapter.tools != ToolSupport::WithoutSchema {
            ToolInputLimit::Unrestricted
        } else if matches!(adapter.protocol, Protocol::Gemini | Protocol::Ollama) {
            ToolInputLimit::NoTools
        } else {
            ToolInputLimit::HistoryOnly
        }
    }

    pub fn request_tool_limit(
        &self,
        options: &TurnOptions,
        facts: &aw_agent_core::provider::target::ModelFacts,
    ) -> ToolInputLimit {
        if facts.supports_tools == Some(false) {
            ToolInputLimit::NoTools
        } else if options.output_schema().is_some() {
            self.schema_tool_limit()
        } else {
            ToolInputLimit::Unrestricted
        }
    }

    /// Validate the exact request before lazy client or credential resolution.
    pub fn validate_invocation(
        &self,
        model: &str,
        messages: &[Message],
        tools: &[ToolSpec],
        turn: Option<(&InvocationContext, &TurnOptions)>,
    ) -> Result<ModelContract> {
        if let Some((ctx, options)) = turn {
            if options.generation.is_some()
                && (ctx.identity.model != model
                    || ctx.scope.is_some()
                    || !matches!(ctx.purpose, aw_agent_core::InvocationPurpose::Chat))
            {
                return Err(Error::Denied(
                    "generation overrides require the selected live Chat Turn",
                ));
            }
            if options.output_schema().is_some()
                && !self.schema_tool_limit().accepts(messages, tools)
            {
                return Err(Error::Unavailable(
                    "this endpoint cannot combine tools and strict schemas",
                ));
            }
        }
        let contract = self.turn_contract(model, turn.map(|(_, options)| options))?;
        let caps = contract.capabilities;
        if caps.tools == Some(false) && !ToolInputLimit::NoTools.accepts(messages, tools) {
            return Err(Error::Unavailable(
                "this endpoint or model cannot accept tools or tool history",
            ));
        }
        if contract.requires_replay() && missing_tool_continuation(messages, tools) {
            return Err(Error::Unavailable(
                "DeepSeek thinking with tools requires the original live assistant continuations",
            ));
        }
        Ok(contract)
    }

    pub fn validate_model_options(&self, model: &str, options: &TurnOptions) -> Result<()> {
        self.turn_contract(model, Some(options)).map(|_| ())
    }

    /// Effective model facts after applying this Turn's controls and any
    /// selected snapshot. Does not change the model's default contract.
    pub fn validate_model_request(
        &self,
        model: &str,
        options: &TurnOptions,
    ) -> Result<aw_agent_core::provider::target::ModelFacts> {
        Ok(self.turn_contract(model, Some(options))?.model_facts())
    }

    fn turn_contract(&self, model: &str, options: Option<&TurnOptions>) -> Result<ModelContract> {
        let request = match options {
            Some(options) => self.request_options(options)?,
            None => None,
        };
        let local = self.generation_contract(model, request.as_deref())?;
        let contract = match options.and_then(AdmittedRequest::from_turn) {
            Some(admitted) => admitted.revalidate(self, model, local)?,
            None => local,
        };
        #[cfg(feature = "prompt-image")]
        if let Some(options) = options.filter(|o| o.has_input_parts()) {
            options.check_model_input(&contract.model_facts())?;
        }
        Ok(contract)
    }

    /// Credential-free preflight shared by direct, lazy and hosted providers.
    pub fn validate_turn_options(&self, options: &TurnOptions) -> Result<()> {
        self.request_options(options).map(|_| ())
    }

    fn request_options<'a>(
        &self,
        options: &'a TurnOptions,
    ) -> Result<Option<Cow<'a, RequestOptions>>> {
        options.validate_input_parts()?;
        if options.is_empty() {
            return Ok(None);
        }
        if self.oauth_connector.is_some() {
            return Err(Error::Unavailable(
                "Turn options are unavailable for this OAuth adapter",
            ));
        }
        if options.has_input_parts() {
            #[cfg(feature = "prompt-image")]
            media::validate(self.adapter(), options)?;
            #[cfg(not(feature = "prompt-image"))]
            return Err(Error::Unavailable(
                "this provider build cannot encode prompt parts",
            ));
        }
        let request = match AdmittedRequest::from_turn(options) {
            Some(admitted) => {
                if options.output_schema().is_some() && admitted.structured_outputs == Some(false) {
                    return Err(Error::Unavailable("selected model rejects strict schemas"));
                }
                Some(&admitted.request)
            }
            None => options.generation()?,
        };
        let protocol = request.and_then(|r| r.schema_protocol);
        if options.output_schema().is_some() {
            let codec = protocol.unwrap_or(Protocol::Responses);
            self.check_schema_protocol(codec)?;
            // Authorize a bare schema just like an explicit codec. Keep the
            // original Turn options and any admitted snapshot untouched.
            if protocol.is_none() {
                return Ok(Some(Cow::Owned(RequestOptions {
                    schema_protocol: Some(codec),
                    ..request.cloned().unwrap_or_default()
                })));
            }
        } else if protocol.is_some() {
            return Err(Error::Unavailable(
                "schema_protocol requires a final answer schema",
            ));
        }
        Ok(request.map(Cow::Borrowed))
    }
}
impl Provider for HttpProvider {
    fn retry_projection(&self, model: &str, messages: &[Message]) -> Option<[u8; 32]> {
        if self.credential.is_some() {
            return None;
        }
        self.profile.chat_retry_projection(model, messages)
    }

    fn round_retry_projection(
        &self,
        model: &str,
        messages: &[Message],
        tools: &[ToolSpec],
    ) -> Option<[u8; 32]> {
        if self.credential.is_some() {
            return None;
        }
        self.profile.round_retry_projection(model, messages, tools)
    }

    fn open_compaction(
        self: std::sync::Arc<Self>,
        config: &(dyn std::any::Any + Send + Sync),
        source: aw_agent_core::compaction::live::WindowSource,
    ) -> Result<Box<dyn aw_agent_core::compaction::live::Window>> {
        compaction::Transport::Direct(self).open(config, source)
    }
    fn recorded_inference(
        &self,
        model: &str,
    ) -> Result<Option<aw_agent_core::provider::target::ModelFacts>> {
        Ok(Some(self.profile.resolve_model(model)?.model_facts()))
    }

    fn validate_turn_options(&self, options: &TurnOptions) -> Result<()> {
        self.profile.validate_turn_options(options)
    }
    fn validate_model_options(&self, model: &str, options: &TurnOptions) -> Result<()> {
        self.profile.validate_model_options(model, options)
    }
    fn validate_model_request(
        &self,
        model: &str,
        options: &TurnOptions,
    ) -> Result<Option<aw_agent_core::provider::target::ModelFacts>> {
        self.profile
            .validate_model_request(model, options)
            .map(Some)
    }
    fn request_tool_limit(
        &self,
        options: &TurnOptions,
        facts: &aw_agent_core::provider::target::ModelFacts,
    ) -> ToolInputLimit {
        self.profile.request_tool_limit(options, facts)
    }
    fn invoke<'a>(
        &'a self,
        context: &'a InvocationContext,
        messages: &'a [Message],
        model: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            self.invoke_with_options(
                context,
                messages,
                model,
                tools,
                sink,
                &TurnOptions::default(),
            )
            .await
        })
    }
    fn invoke_with_options<'a>(
        &'a self,
        context: &'a InvocationContext,
        messages: &'a [Message],
        model: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
        options: &'a TurnOptions,
    ) -> ModelFuture<'a> {
        Box::pin(self.execute(messages, model, tools, sink, Some((context, options)), None))
    }
    fn invoke_admitted<'a>(
        &'a self,
        invocation: aw_agent_core::provider::AdmittedInvocation<'a>,
        messages: &'a [Message],
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
        options: &'a TurnOptions,
    ) -> ModelFuture<'a> {
        let ctx = invocation.context();
        Box::pin(self.execute(
            messages,
            &ctx.identity.model,
            tools,
            sink,
            Some((ctx, options)),
            Some(invocation),
        ))
    }
    fn supports_tools(&self) -> bool {
        self.profile.supports_tools()
    }
    fn stream_tools<'a>(
        &'a self,
        messages: &'a [Message],
        model: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(self.execute(messages, model, tools, sink, None, None))
    }
    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        model: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            Ok(self
                .execute(messages, model, &[], sink, None, None)
                .await?
                .meta)
        })
    }
}

/// Lazily creates the HTTP client on the first call. Configuration/SDK construction
/// has no socket, credentials read, model discovery or server-side inference.
pub struct LazyHttpProvider {
    profile: Profile,
    meter: Option<crate::metering::Meter>,
    idle_timeout: Duration,
    client: tokio::sync::OnceCell<HttpProvider>,
}
impl LazyHttpProvider {
    pub fn with_meter(mut self, meter: crate::metering::Meter) -> Self {
        if let Some(provider) = self.client.get_mut() {
            provider.meter = Some(meter.clone());
        }
        self.meter = Some(meter);
        self
    }

    async fn get(&self) -> Result<&HttpProvider> {
        self.client
            .get_or_try_init(|| async {
                let mut provider = HttpProvider::new(self.profile.clone(), self.idle_timeout)?;
                provider.meter = self.meter.clone();
                Ok(provider)
            })
            .await
    }
    pub fn new(profile: Profile, idle_timeout: Duration) -> Result<Self> {
        profile.validate()?;
        Ok(Self {
            profile,
            idle_timeout,
            client: tokio::sync::OnceCell::new(),
            meter: None,
        })
    }
}
impl Provider for LazyHttpProvider {
    fn retry_projection(&self, model: &str, messages: &[Message]) -> Option<[u8; 32]> {
        self.profile.chat_retry_projection(model, messages)
    }

    fn round_retry_projection(
        &self,
        model: &str,
        messages: &[Message],
        tools: &[ToolSpec],
    ) -> Option<[u8; 32]> {
        self.profile.round_retry_projection(model, messages, tools)
    }

    fn invoke_admitted<'a>(
        &'a self,
        invocation: aw_agent_core::provider::AdmittedInvocation<'a>,
        messages: &'a [Message],
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
        options: &'a TurnOptions,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            let context = invocation.context();
            let model = &context.identity.model;
            self.profile
                .validate_invocation(model, messages, tools, Some((context, options)))?;
            self.get()
                .await?
                .invoke_admitted(invocation, messages, tools, sink, options)
                .await
        })
    }
    fn open_compaction(
        self: std::sync::Arc<Self>,
        config: &(dyn std::any::Any + Send + Sync),
        source: aw_agent_core::compaction::live::WindowSource,
    ) -> Result<Box<dyn aw_agent_core::compaction::live::Window>> {
        compaction::Transport::Lazy(self).open(config, source)
    }
    fn recorded_inference(
        &self,
        model: &str,
    ) -> Result<Option<aw_agent_core::provider::target::ModelFacts>> {
        Ok(Some(self.profile.resolve_model(model)?.model_facts()))
    }

    fn validate_turn_options(&self, options: &TurnOptions) -> Result<()> {
        self.profile.validate_turn_options(options)
    }
    fn validate_model_options(&self, model: &str, options: &TurnOptions) -> Result<()> {
        self.profile.validate_model_options(model, options)
    }
    fn validate_model_request(
        &self,
        model: &str,
        options: &TurnOptions,
    ) -> Result<Option<aw_agent_core::provider::target::ModelFacts>> {
        self.profile
            .validate_model_request(model, options)
            .map(Some)
    }
    fn request_tool_limit(
        &self,
        options: &TurnOptions,
        facts: &aw_agent_core::provider::target::ModelFacts,
    ) -> ToolInputLimit {
        self.profile.request_tool_limit(options, facts)
    }
    fn invoke<'a>(
        &'a self,
        context: &'a InvocationContext,
        messages: &'a [Message],
        model: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            self.invoke_with_options(
                context,
                messages,
                model,
                tools,
                sink,
                &TurnOptions::default(),
            )
            .await
        })
    }
    fn invoke_with_options<'a>(
        &'a self,
        context: &'a InvocationContext,
        messages: &'a [Message],
        model: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
        options: &'a TurnOptions,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            self.profile
                .validate_invocation(model, messages, tools, Some((context, options)))?;
            let client = self.get().await?;
            client
                .invoke_with_options(context, messages, model, tools, sink, options)
                .await
        })
    }
    fn supports_tools(&self) -> bool {
        self.profile.supports_tools()
    }
    fn stream_tools<'a>(
        &'a self,
        messages: &'a [Message],
        model: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            self.profile.validate_generation(model, messages, tools)?;
            let client = self.get().await?;
            client.stream_tools(messages, model, tools, sink).await
        })
    }
    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        model: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            self.profile.validate_generation(model, messages, &[])?;
            let client = self.get().await?;
            client.stream(messages, model, sink).await
        })
    }
}

#[cfg(test)]
mod tool_body_tests {
    use super::*;
    use aw_agent_core::{Role, ToolCall};

    #[test]
    fn conflicting_or_incomplete_failure_codes_are_not_limit_proof() {
        for body in [
            r#"{"error":{"code":"rate_limit_exceeded","type":"insufficient_quota"}}"#,
            r#"{"error":{"code":"unknown","type":"rate_limit_error"}}"#,
            r#"{"error":{"code":"rate_limit_exceeded","code":"insufficient_credits"}}"#,
            r#"{"error":["rate_limit_exceeded",null]}"#,
            r#"[{"code":"insufficient_credits"}]"#,
            r#"{"error":{"type":"rate_limit_error"}} trailing"#,
        ] {
            assert_eq!(limit_kind(body.as_bytes()), None);
        }
    }

    #[tokio::test]
    async fn selected_environment_credential_is_pinned_per_provider_adapter() {
        // Unique variable avoids affecting other provider tests or configured
        // user account credentials. No network activity occurs in this test.
        const ENV: &str = "AW_NATIVE_R3A_PROVIDER_PIN_FIXTURE";
        let mut profile = crate::config::builtins().remove("anthropic").unwrap();
        profile.api_key_env = Some(ENV.into());
        let adapter = HttpProvider::new(profile, Duration::from_secs(1)).unwrap();
        std::env::set_var(ENV, "fixture-key-one");
        assert_eq!(
            adapter.selected_env_credential(ENV).await.unwrap().as_str(),
            "fixture-key-one"
        );
        std::env::set_var(ENV, "fixture-key-two");
        assert!(matches!(
            adapter.selected_env_credential(ENV).await,
            Err(Error::Denied(_))
        ));
        std::env::remove_var(ENV);
        assert!(adapter.selected_env_credential(ENV).await.is_err());
    }

    #[test]
    fn route_capabilities_control_preflight_and_wire_body() {
        let presets = crate::config::builtins();
        for name in ["perplexity", "hyperbolic", "mira"] {
            let profile = presets[name].clone();
            let eager = HttpProvider::new(profile.clone(), Duration::from_secs(1)).unwrap();
            let lazy = LazyHttpProvider::new(profile, Duration::from_secs(1)).unwrap();
            assert!(!eager.supports_tools() && !lazy.supports_tools());
            let history = [Message::text(1, Role::Tool, "result")];
            assert!(eager
                .request_body(&history, "model", &[], None, None)
                .is_err());
        }
        let xai =
            HttpProvider::new(presets["xai-responses"].clone(), Duration::from_secs(1)).unwrap();
        let messages = [
            Message::text(1, Role::System, "system"),
            Message::text(2, Role::User, "hello"),
        ];
        assert_eq!(xai.profile.schema_tool_limit(), ToolInputLimit::HistoryOnly);
        let body = xai.body(&messages, "model");
        assert!(body.get("instructions").is_none());
        assert_eq!(body["input"][0]["role"], "system");
        assert_eq!(body["input"][0]["content"], "system");
    }

    #[test]
    fn chat_continuation_is_private_and_bound_to_model_endpoint_and_calls() {
        use decode::OpenAiDecoder;
        let profile = crate::config::Preset::named("deepseek").unwrap().profile();
        let scope = Continuation::new(
            &profile,
            "m",
            profile.resolve_model("m").unwrap(),
            None,
            &[],
        )
        .unwrap();
        let mut decoder = OpenAiDecoder::for_chat(true, Dialect::Deepseek);
        let event = json!({"choices":[{"delta":{"reasoning_content":"private fixture",
            "tool_calls":[{"index":0,"id":"a","function":{"name":"read","arguments":"{}"}}]},
            "finish_reason":"tool_calls"}]});
        assert!(decoder.event(&event.to_string()).unwrap().text.is_none());
        decoder.event("[DONE]").unwrap();
        let mut reply = decoder.finish().unwrap();
        scope.bind(&mut reply).unwrap();
        assert!(!serde_json::to_string(&reply)
            .unwrap()
            .contains("private fixture"));
        let mut assistant = Message::text(1, Role::Assistant, "");
        assert!(!format!("{reply:?}").contains("private fixture"));
        assistant.tool_calls = reply.tool_calls;
        assistant.provider_context = reply.provider_context;
        assert!(!format!("{assistant:?}").contains("private fixture"));
        let encode = |p: &Profile, model: &str, m: &Message| {
            let scope = Continuation::new(
                p,
                model,
                p.resolve_model(model).unwrap(),
                None,
                std::slice::from_ref(m),
            )
            .unwrap();
            chat::body(
                p,
                p.resolve_model(model)?,
                std::slice::from_ref(m),
                model,
                None,
                Some(&scope),
            )
        };
        assert_eq!(
            encode(&profile, "m", &assistant).unwrap()["messages"][0]["reasoning_content"],
            "private fixture"
        );
        let request = crate::config::RequestOptions {
            max_tokens: Some(1024),
            ..Default::default()
        };
        let changed = profile.resolve_request("m", &request).unwrap();
        let scope = Continuation::new(
            &profile,
            "m",
            changed,
            None,
            std::slice::from_ref(&assistant),
        )
        .unwrap();
        assert!(Continuation::replay(Some(&scope), 0, &assistant).is_err());
        assert!(encode(&profile, "other", &assistant).is_err());
        let other = crate::config::Preset::named("moonshot").unwrap().profile();
        assert!(encode(&other, "m", &assistant).is_err());
        let mut sibling = profile.clone();
        sibling.dialect = Some(Dialect::ReasoningContent);
        assert!(encode(&sibling, "m", &assistant).is_err());
        let changed = [Message::text(0, Role::User, "different"), assistant.clone()];
        let scope = Continuation::new(
            &profile,
            "m",
            profile.resolve_model("m").unwrap(),
            None,
            &changed,
        )
        .unwrap();
        assert!(Continuation::replay(Some(&scope), 1, &changed[1]).is_err());
        let mut lost = assistant.clone();
        lost.provider_context = None;
        assert!(profile.validate_generation("m", &[lost], &[]).is_err());
        assistant.tool_calls[0].id = "b".into();
        assert!(encode(&profile, "m", &assistant).is_err());
    }

    #[test]
    fn preflight_checks_manual_model_paths_before_dispatch() {
        use crate::config::{ProviderKind, RequestOptions};
        let presets = crate::config::builtins();
        let azure = Profile::for_endpoint(ProviderKind::Azure, "https://resource.example");
        let deployment = "a".repeat(65);
        for (profile, model, valid) in [
            (&presets["openrouter"], "team/writer", true),
            (&presets["gemini"], "models/writer", true),
            (&azure, &deployment[..64], true),
            (&azure, "team/writer", false),
            (&azure, deployment.as_str(), false),
            (&presets["gemini"], "team/writer", false),
        ] {
            let request = profile.resolve_request(model, &RequestOptions::default());
            let generation = profile.validate_generation(model, &[], &[]);
            assert_eq!(
                (request.is_ok(), generation.is_ok()),
                (valid, valid),
                "{:?} {model}",
                profile.kind
            );
        }
    }

    #[test]
    fn native_options_follow_the_recipe_and_the_exact_model() {
        use crate::config::{Preset, RouterReasoning, Verbosity};
        let mut router = Preset::named("openrouter").unwrap().profile();
        router.max_tokens = Some(2048);
        router.options = Some(GenerationOptions::Openrouter {
            reasoning: RouterReasoning::MaxTokens(1024),
        });
        router
            .apply_api_overrides(None, Some("https://custom.example/v1"), None)
            .unwrap();
        assert_eq!(
            router.adapter().endpoint.catalog,
            crate::config::CatalogRoute::Models
        );
        let preview = |p: Profile| {
            HttpProvider::new(p, Duration::from_secs(1))
                .unwrap()
                .body(&[], "model")
        };
        assert_eq!(
            preview(router.clone())["reasoning"],
            json!({"max_tokens":1024})
        );
        router.max_tokens = Some(1024);
        assert!(router.validate().is_err());
        for (reasoning, expected) in [
            (RouterReasoning::Disabled, json!({"effort":"none"})),
            (RouterReasoning::Enabled, json!({"enabled":true})),
            (
                RouterReasoning::Effort(crate::config::ReasoningEffort::High),
                json!({"effort":"high"}),
            ),
        ] {
            router.options = Some(GenerationOptions::Openrouter { reasoning });
            let body = preview(router.clone());
            assert_eq!(body["reasoning"], expected);
            assert!(body.get("reasoning_effort").is_none());
        }
        let mut responses = Preset::named("openai-responses").unwrap().profile();
        responses.options = Some(GenerationOptions::Responses {
            verbosity: Verbosity::Low,
        });
        assert_eq!(preview(responses.clone())["text"]["verbosity"], "low");
        responses.temperature = Some(0.7);
        responses.reasoning_effort = Some(crate::config::ReasoningEffort::High);
        assert!(responses.resolve_model("model").is_err());
        responses.temperature = None;
        let messages = Preset::named("anthropic").unwrap().profile();
        assert_eq!(
            messages.resolve_model("model").unwrap().max_tokens,
            Some(4096)
        );
        assert_eq!(preview(messages)["max_tokens"], 4096);
        responses.dialect = Some(Dialect::Deepseek);
        assert!(responses.validate().is_err());
    }

    fn plan_profile() -> Result<Profile> {
        Ok(crate::config::parse(
            r#"
[profiles.plan]
kind = "openai-responses"
base_url = "https://plan.invalid/v1"
oauth_connector = "fixture"
oauth_host_id = "urn:uuid:00000000-0000-4000-8000-000000000001"
max_tokens = 64
temperature = 0.2
[profiles.plan.policy.models.tuned]
max_tokens = 96
temperature = 0.5
[profiles.plan.policy.models.capped]
constraints.max_tokens = 512
[profiles.plan.policy.models.delegated]
overrides.max_tokens = ["workspace", "project", "user", "session", "request"]
[model_policy.organization.providers.plan.models.bounded]
constraints.temperature = [0.0, 1.0]
[model_policy.organization.providers.plan.models.locked]
overrides.max_tokens = []
"#,
            None,
        )?
        .connection("plan")
        .unwrap())
    }

    #[test]
    fn oauth_responses_omit_advisory_tuning_after_policy_resolution() -> Result<()> {
        let plan = plan_profile()?;
        let timeout = Duration::from_secs(1);
        let http = HttpProvider::new(plan.clone(), timeout)?;
        for (id, cap, temp) in [
            ("tuned", 96, 0.5),
            ("plain", 64, 0.2),
            ("delegated", 64, 0.2),
        ] {
            let saved = plan.resolve_model(id)?;
            assert_eq!(
                (saved.max_tokens, saved.temperature),
                (Some(cap), Some(temp))
            );
            let admitted = plan.validate_generation(id, &[], &[])?;
            let body = http.request_body(&[], id, &[], None, None)?;
            assert_eq!(body["store"], false);
            assert!(
                body.get("max_output_tokens").is_none() && body.get("temperature").is_none(),
                "{body}"
            );
            assert_eq!((admitted.max_tokens, admitted.temperature), (None, None));
        }
        let mut limited = plan.clone();
        limited.capabilities.context_tokens = Some(64);
        assert_eq!(limited.resolve_model("tuned")?.max_tokens, Some(96));
        assert!(matches!(
            limited.validate_generation("tuned", &[], &[]),
            Err(Error::Unavailable(
                "max_tokens exceeds selected model capacity"
            ))
        ));
        assert_eq!(limited.resolve_model("plain")?.max_tokens, Some(64));
        let admitted = limited.validate_generation("plain", &[], &[])?;
        assert_eq!((admitted.max_tokens, admitted.temperature), (None, None));

        let mut api = plan;
        api.oauth_connector = None;
        api.oauth_host_id = None;
        let http = HttpProvider::new(api, timeout)?;
        let body = http.request_body(&[], "tuned", &[], None, None)?;
        assert_eq!(body["max_output_tokens"], 96);
        assert_eq!(body["temperature"], 0.5);
        Ok(())
    }

    #[test]
    fn oauth_responses_refuse_required_tuning_before_refresh() -> Result<()> {
        let plan = plan_profile()?;
        assert_eq!(plan.resolve_model("capped")?.max_tokens, Some(64));
        for id in ["capped", "bounded", "locked"] {
            assert!(
                matches!(
                    plan.validate_generation(id, &[], &[]),
                    Err(Error::Unavailable(_))
                ),
                "{id}"
            );
        }
        let session = serde_json::from_str(r#"{"models":{"plain":{"max_tokens":32}}}"#).unwrap();
        let session = plan.with_session_policy(Some(session))?;
        assert!(matches!(
            session.validate_generation("plain", &[], &[]),
            Err(Error::Unavailable(_))
        ));
        let reset = serde_json::from_str(r#"{"models":{"plain":{"reset":["all"]}}}"#).unwrap();
        plan.with_session_policy(Some(reset))?
            .validate_generation("plain", &[], &[])?;
        assert!(plan.resolve_request("plain", &Default::default()).is_err());
        Ok(())
    }

    #[test]
    fn native_thinking_budgets_use_the_selected_model_and_effective_ceiling() -> Result<()> {
        use crate::config::{Preset, ReasoningEffort, RequestOptions};
        let mut messages = Preset::named("anthropic").unwrap().profile();
        messages.options = Some(GenerationOptions::Anthropic {
            budget_tokens: 2048,
        });
        let http = HttpProvider::new(messages.clone(), Duration::from_secs(1))?;
        assert_eq!(
            http.body(&[], "m")["thinking"],
            json!({"type":"enabled","budget_tokens":2048})
        );
        // The inherited Messages maximum is 4096. An explicit smaller
        // request can fit the local model without changing that default.
        messages.capabilities.context_tokens = Some(2049);
        assert!(messages.validate_generation("m", &[], &[]).is_err());
        let mut request = RequestOptions {
            max_tokens: Some(2048),
            ..Default::default()
        };
        assert!(messages.resolve_request("m", &request).is_err());
        request.max_tokens = Some(2049);
        assert_eq!(
            messages.resolve_request("m", &request)?.thinking,
            Some(true)
        );
        request.reasoning_effort = Some(ReasoningEffort::High);
        assert!(messages.resolve_request("m", &request).is_err());
        messages.capabilities.context_tokens = None;
        messages.capabilities.thinking = Some(false);
        assert!(messages
            .resolve_request("m", &RequestOptions::default())
            .is_err());
        messages.options = None;
        messages.temperature = Some(1.1);
        assert!(messages.validate().is_err());

        let mut gemini = Preset::named("gemini").unwrap().profile();
        gemini.options = Some(GenerationOptions::Gemini {
            thinking_budget: 128,
        });
        let http = HttpProvider::new(gemini.clone(), Duration::from_secs(1))?;
        let prompt = [Message::text(1, Role::User, "go")];
        assert_eq!(
            http.body(&prompt, "models/gemini-2.5-pro")["generationConfig"]["thinkingConfig"],
            json!({"thinkingBudget":128})
        );
        assert!(gemini.resolve_model("gemini-2.5-flash-lite").is_err());
        assert!(gemini.resolve_model("gemini-3-pro-preview").is_err());
        gemini.options = Some(GenerationOptions::Gemini { thinking_budget: 0 });
        assert!(gemini.resolve_model("gemini-2.5-pro").is_err());
        assert_eq!(
            gemini.resolve_model("gemini-2.5-flash")?.thinking,
            Some(false)
        );
        gemini.options = Some(GenerationOptions::Gemini {
            thinking_budget: -1,
        });
        assert_eq!(gemini.resolve_model("gemini-2.5-pro")?.thinking, Some(true));
        Ok(())
    }

    #[test]
    fn openai_emits_tool_call_and_result_link() {
        let p = crate::config::builtins().remove("llama").unwrap();
        let h = HttpProvider::new(p, Duration::from_secs(10)).unwrap();
        let mut a = Message::text(1, Role::Assistant, "");
        a.tool_calls.push(ToolCall {
            id: "c1".into(),
            name: "read".into(),
            arguments: json!({"path":"a"}),
        });
        let mut t = Message::text(2, Role::Tool, "result");
        t.tool_call_id = Some("c1".into());
        t.name = Some("read".into());
        let body = h.body(&[a, t], "m");
        assert_eq!(
            body["messages"][0]["tool_calls"][0]["function"]["arguments"],
            "{\"path\":\"a\"}"
        );
        assert_eq!(body["messages"][1]["tool_call_id"], "c1");
    }
    #[test]
    fn responses_system_message_becomes_instructions_not_input() {
        let p = crate::config::builtins()
            .remove("openai-responses")
            .unwrap();
        let h = HttpProvider::new(p, Duration::from_secs(10)).unwrap();
        let system = Message::text(1, Role::System, "system rules");
        let user = Message::text(2, Role::User, "hello");
        let body = h.body(&[system, user], "m");
        assert_eq!(body["instructions"], "system rules");
        assert_eq!(body["input"].as_array().unwrap().len(), 1);
        assert_eq!(body["input"][0]["role"], "user");
        assert_eq!(body["store"], false);
        assert_eq!(body["stream"], true);
    }

    fn private_tool_body(
        h: &HttpProvider,
        mut assistant: Message,
        tool: Message,
        private: &str,
    ) -> Value {
        let scope = Continuation::new(
            &h.profile,
            "m",
            h.profile.resolve_model("m").unwrap(),
            None,
            &[],
        )
        .unwrap();
        let mut reply = ModelReply {
            tool_calls: assistant.tool_calls.clone(),
            provider_context: Some(private.into()),
            ..ModelReply::default()
        };
        scope.bind(&mut reply).unwrap();
        assistant.provider_context = reply.provider_context;
        let messages = [assistant, tool];
        assert!(h.body(&messages, "m").is_null());
        let mut sibling = h.profile.clone();
        sibling.base_url = "http://127.0.0.1:10099".into();
        let scope = Continuation::new(
            &h.profile,
            "m",
            h.profile.resolve_model("m").unwrap(),
            None,
            &messages,
        )
        .unwrap();
        let other = Continuation::new(
            &sibling,
            "m",
            sibling.resolve_model("m").unwrap(),
            None,
            &messages,
        )
        .unwrap();
        assert!(h
            .request_body(&messages, "m", &[], None, Some(&other))
            .is_err());
        h.request_body(&messages, "m", &[], None, Some(&scope))
            .unwrap()
    }

    #[test]
    fn responses_body_is_stateless_and_replays_opaque_reasoning_items() {
        let p = crate::config::builtins()
            .remove("openai-responses")
            .unwrap();
        let h = HttpProvider::new(p, Duration::from_secs(10)).unwrap();
        let mut assistant = Message::text(1, Role::Assistant, "");
        assistant.tool_calls.push(ToolCall {
            id: "call_1".into(),
            name: "read".into(),
            arguments: json!({"path":"a"}),
        });
        let mut tool = Message::text(2, Role::Tool, "result");
        tool.tool_call_id = Some("call_1".into());
        tool.name = Some("read".into());
        let body = private_tool_body(
            &h,
            assistant,
            tool,
            r#"[{"id":"rs_1","type":"reasoning","summary":[],"encrypted_content":"opaque"}]"#,
        );
        assert_eq!(body["store"], false);
        assert_eq!(body["stream"], true);
        assert_eq!(body["input"][0]["type"], "reasoning");
        assert_eq!(body["input"][1]["type"], "function_call");
        assert_eq!(body["input"][2]["type"], "function_call_output");
        assert_eq!(body["input"][2]["call_id"], "call_1");
        assert!(body.get("messages").is_none());
    }

    #[test]
    fn reasoning_effort_uses_provider_native_wire_fields_without_silent_remapping() {
        let message = Message::text(1, Role::User, "hello");

        let mut chat = crate::config::builtins().remove("openai").unwrap();
        chat.reasoning_effort = Some(crate::config::ReasoningEffort::Xhigh);
        let provider = HttpProvider::new(chat, Duration::from_secs(10)).unwrap();
        let body = provider.body(std::slice::from_ref(&message), "m");
        assert_eq!(body["reasoning_effort"], "xhigh");
        assert!(body.get("temperature").is_none());

        let mut responses = crate::config::builtins()
            .remove("openai-responses")
            .unwrap();
        responses.reasoning_effort = Some(crate::config::ReasoningEffort::Max);
        let provider = HttpProvider::new(responses, Duration::from_secs(10)).unwrap();
        let body = provider.body(std::slice::from_ref(&message), "m");
        assert_eq!(body["reasoning"]["effort"], "max");
        assert!(body.get("temperature").is_none());

        let mut instant = crate::config::builtins().remove("openai").unwrap();
        instant.reasoning_effort = Some(crate::config::ReasoningEffort::Instant);
        instant.temperature = Some(0.5);
        let provider = HttpProvider::new(instant, Duration::from_secs(10)).unwrap();
        let body = provider.body(std::slice::from_ref(&message), "m");
        assert_eq!(body["reasoning_effort"], "none");
        assert_eq!(body["temperature"], 0.5);
    }

    #[test]
    fn opening_retry_projection_matches_the_encoded_post_not_message_ids() -> Result<()> {
        let timeout = Duration::from_secs(1);
        for (name, domain) in [
            ("ollama", "aw-ollama-chat-v1\0"),
            ("llama", "aw-llamacpp-chat-v1\0"),
            ("llamacpp", "aw-llamacpp-chat-v1\0"),
            ("ollama-chat", "aw-ollama-openai-chat-v1\0"),
            ("zerogravity", "aw-zerogravity-chat-v1\0"),
            (
                "ollama-anthropic",
                "aw-ollama-messages-v1\0anthropic-version:2023-06-01\0",
            ),
        ] {
            let mut profile = crate::config::Preset::named(name).unwrap().profile();
            profile.max_tokens = Some(128);
            let http = HttpProvider::new(profile.clone(), timeout)?;
            let lazy = LazyHttpProvider::new(profile.clone(), timeout)?;
            let mut messages = [
                Message::text(1, Role::Assistant, "earlier"),
                Message::text(2, Role::User, "next"),
            ];
            let endpoint = profile.inference_endpoint("m")?;
            let body = http.request_body(&messages, "m", &[], None, None)?;
            if name == "ollama-anthropic" {
                let request = http.client.post(endpoint.clone()).json(&body);
                let request = http.adapter.authorize_http(request, None)?.build().unwrap();
                let version = request.headers()["anthropic-version"].to_str().unwrap();
                let expected = format!("aw-ollama-messages-v1\0anthropic-version:{version}\0");
                assert_eq!(domain, expected);
            }
            let expected = chat_post_digest(domain.as_bytes(), &endpoint, body).unwrap();
            assert_eq!(http.retry_projection("m", &messages), Some(expected));
            messages[1].id += 1024;
            assert_eq!(lazy.retry_projection("m", &messages), Some(expected));
            assert_ne!(lazy.retry_projection("other", &messages).unwrap(), expected);
            assert!(lazy.client.get().is_none());

            let mut other = profile.clone();
            if name == "ollama" {
                other.base_url = "http://127.0.0.1:11435".into();
                assert_ne!(
                    other.chat_retry_projection("m", &messages).unwrap(),
                    expected
                );
            } else {
                other.base_url = "https://example.invalid/v1".into();
                assert!(other.chat_retry_projection("m", &messages).is_none());
            }
            messages[1].content.push('!');
            assert_ne!(lazy.retry_projection("m", &messages).unwrap(), expected);
            messages[0].provider_context = Some("private".into());
            assert!(lazy.retry_projection("m", &messages).is_none());
            profile.api_key_env = Some("AW_FIXTURE_KEY".into());
            let keyed = LazyHttpProvider::new(profile, timeout)?;
            assert!(keyed.retry_projection("m", &messages[1..]).is_none());
        }
        Ok(())
    }

    #[test]
    fn round_retry_projection_binds_the_visible_tool_post_only() -> Result<()> {
        let timeout = Duration::from_secs(1);
        for (name, domain) in [
            ("ollama", "aw-ollama-chat-v1\0"),
            ("llama", "aw-llamacpp-chat-v1\0"),
            ("llamacpp", "aw-llamacpp-chat-v1\0"),
            ("ollama-chat", "aw-ollama-openai-chat-v1\0"),
        ] {
            let mut profile = crate::config::Preset::named(name).unwrap().profile();
            let http = HttpProvider::new(profile.clone(), timeout)?;
            let lazy = LazyHttpProvider::new(profile.clone(), timeout)?;
            let tools = [ToolSpec {
                name: "read".into(),
                description: "Read a file".into(),
                parameters: json!({"type":"object","properties":{"path":{"type":"string"}}}),
                effect: aw_agent_core::ToolEffect::Read,
            }];
            let mut assistant = Message::text(2, Role::Assistant, "Checking");
            assistant.tool_calls.push(ToolCall {
                id: "c1".into(),
                name: "read".into(),
                arguments: json!({"path":"a"}),
            });
            let mut result = Message::text(3, Role::Tool, "original");
            result.tool_call_id = Some("c1".into());
            result.name = Some("read".into());
            let messages = [Message::text(1, Role::User, "look"), assistant, result];
            let contract = profile.validate_generation("m", &messages, &tools)?;
            let continuation = (contract.protocol == Protocol::Ollama)
                .then(|| Continuation::new(&profile, "m", contract, None, &messages))
                .transpose()?;
            let body = http.request_body(&messages, "m", &tools, None, continuation.as_ref())?;
            assert_eq!(
                body["tools"][0]["function"]["parameters"],
                tools[0].parameters
            );
            let endpoint = profile.inference_endpoint("m")?;
            let expected = chat_post_digest(domain.as_bytes(), &endpoint, body).unwrap();
            let project = |history: &[Message], specs: &[ToolSpec]| {
                lazy.round_retry_projection("m", history, specs)
            };
            assert_eq!(
                http.round_retry_projection("m", &messages, &tools),
                Some(expected)
            );
            assert_eq!(project(&messages, &tools), Some(expected));
            assert!(http.retry_projection("m", &messages).is_none());
            assert!(project(&messages, &[]).is_none());

            let mut changed = tools.clone();
            changed[0].parameters["required"] = json!(["path"]);
            assert_ne!(project(&messages, &changed).unwrap(), expected);
            changed[0].name = "other".into();
            assert!(project(&messages, &changed).is_none());
            let mut batch = messages.to_vec();
            let mut second = messages[1].tool_calls[0].clone();
            second.id = "c2".into();
            batch[1].tool_calls.push(second);
            let mut result = messages[2].clone();
            result.id = 4;
            result.tool_call_id = Some("c2".into());
            batch.push(result);
            assert_ne!(project(&batch, &tools).unwrap(), expected);
            assert!(project(&batch[..3], &tools).is_none());
            batch.swap(2, 3);
            assert!(project(&batch, &tools).is_none());

            let mut history = messages.clone();
            history[2].content.push('!');
            assert_ne!(project(&history, &tools).unwrap(), expected);
            history[2].name = Some("other".into());
            assert!(project(&history, &tools).is_none());
            let mut history = messages.clone();
            history[1].provider_context = Some("private".into());
            assert!(project(&history, &tools).is_none());
            history[1].provider_context = None;
            history[0].content.push_str("\n[attachment image/png]");
            assert!(project(&history, &tools).is_none());
            assert!(lazy.client.get().is_none());

            let keyed = HttpProvider::new_with_credential(
                profile.clone(),
                Zeroizing::new("fixture".into()),
                timeout,
            )?;
            assert!(keyed
                .round_retry_projection("m", &messages, &tools)
                .is_none());
            profile.max_tokens = Some(128);
            let tuned = LazyHttpProvider::new(profile, timeout)?;
            assert!(tuned
                .round_retry_projection("m", &messages, &tools)
                .is_none());
        }
        Ok(())
    }

    #[test]
    fn round_retry_projection_preserves_public_progress_across_batches() -> Result<()> {
        use aw_agent_core::ToolEffect::{Read, Write};

        let tools = [
            ("edit", Write),
            ("find", Read),
            ("grep", Read),
            ("ls", Read),
            ("read", Read),
            ("write", Write),
        ]
        .map(|(name, effect)| ToolSpec {
            name: name.into(),
            description: name.into(),
            parameters: json!({"type":"object"}),
            effect,
        });
        let call = |id: &str, name: &str, arguments| ToolCall {
            id: id.into(),
            name: name.into(),
            arguments,
        };
        let result = |id, call: &ToolCall, output: &str| Message {
            name: Some(call.name.clone()),
            tool_call_id: Some(call.id.clone()),
            ..Message::text(id, Role::Tool, output)
        };
        let mut first = Message::text(4, Role::Assistant, "Saving and checking.");
        first.tool_calls = vec![
            call("a", "write", json!({"path":"a","content":"ok"})),
            call("b", "ls", json!({"path":"."})),
        ];
        let mut second = Message::text(7, Role::Assistant, "One more check.");
        second.tool_calls = vec![call("c", "ls", json!({"path":"sub"}))];
        let history = [
            Message::text(0, Role::System, "rules"),
            Message::text(1, Role::User, "earlier"),
            Message::text(2, Role::Assistant, "answer"),
            Message::text(3, Role::User, "save"),
            first.clone(),
            result(5, &first.tool_calls[0], "saved"),
            result(6, &first.tool_calls[1], "a sub"),
            second.clone(),
            result(8, &second.tool_calls[0], "empty"),
        ];
        for (name, domain) in [
            ("ollama", "aw-ollama-chat-v1\0"),
            ("ollama-chat", "aw-ollama-openai-chat-v1\0"),
        ] {
            let profile = crate::config::Preset::named(name).unwrap().profile();
            let http = HttpProvider::new(profile, Duration::from_secs(1))?;
            let project = |messages: &[Message], specs: &[ToolSpec]| {
                http.round_retry_projection("m", messages, specs)
            };
            let endpoint = http.profile.inference_endpoint("m")?;
            let body = http.request_body(&history, "m", &tools, None, None)?;
            let calls = &body["messages"][4]["tool_calls"];
            assert_eq!(calls[0]["function"]["name"], "write");
            assert_eq!(calls[1]["function"]["name"], "ls");
            let expected = chat_post_digest(domain.as_bytes(), &endpoint, body).unwrap();
            assert_eq!(project(&history, &tools), Some(expected));
            assert!(project(&history, &tools[..5]).is_none());
            let mut changed = history.clone();
            changed[4].content.push('!');
            assert_ne!(project(&changed, &tools).unwrap(), expected);
            changed[7].tool_calls[0].id = "b".into();
            changed[8].tool_call_id = Some("b".into());
            assert!(project(&changed, &tools).is_none());
            let mut mixed = history.to_vec();
            mixed.push(Message::text(9, Role::User, "steer"));
            assert_ne!(project(&mixed, &tools).unwrap(), expected);
            mixed.swap(8, 9);
            assert!(project(&mixed, &tools).is_none());
            let mut specs = tools.clone();
            specs.reverse();
            assert_ne!(project(&history, &specs).unwrap(), expected);
            specs[0].effect = Read;
            assert!(project(&history, &specs).is_none());
        }
        for name in ["ollama-anthropic", "zerogravity", "openai"] {
            let preset = crate::config::Preset::named(name).unwrap();
            let profile = Profile::for_endpoint(preset.kind, preset.base_url);
            assert!(profile
                .round_retry_projection("m", &history, &tools)
                .is_none());
        }
        Ok(())
    }

    #[test]
    fn ollama_reasoning_effort_is_truthfully_boolean() {
        let mut instant = crate::config::builtins().remove("ollama").unwrap();
        instant.reasoning_effort = Some(crate::config::ReasoningEffort::Instant);
        let provider = HttpProvider::new(instant, Duration::from_secs(10)).unwrap();
        let body = provider.body(&[Message::text(1, Role::User, "hello")], "m");
        assert_eq!(body["think"], false);

        let mut high = crate::config::builtins().remove("ollama").unwrap();
        high.reasoning_effort = Some(crate::config::ReasoningEffort::High);
        let provider = HttpProvider::new(high, Duration::from_secs(10)).unwrap();
        let body = provider.body(&[Message::text(1, Role::User, "hello")], "m");
        assert_eq!(body["think"], true);

        let mut invalid = crate::config::builtins().remove("ollama").unwrap();
        invalid.reasoning_effort = Some(crate::config::ReasoningEffort::Xhigh);
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn ollama_defaults_to_visible_answer_and_respects_explicit_thinking() {
        let mut profile = crate::config::builtins().remove("ollama").unwrap();
        let visible = HttpProvider::new(profile.clone(), Duration::from_secs(10)).unwrap();
        let body = visible.body(&[Message::text(1, Role::User, "hello")], "m");
        assert_eq!(body["think"], false);

        profile.think = Some(true);
        let thinking = HttpProvider::new(profile, Duration::from_secs(10)).unwrap();
        let body = thinking.body(&[Message::text(1, Role::User, "hello")], "m");
        assert_eq!(body["think"], true);
    }

    #[test]
    fn native_ollama_preserves_objects_and_tool_name() {
        let p = crate::config::builtins().remove("ollama").unwrap();
        let h = HttpProvider::new(p, Duration::from_secs(10)).unwrap();
        let mut a = Message::text(1, Role::Assistant, "");
        a.tool_calls.push(ToolCall {
            id: "c1".into(),
            name: "read".into(),
            arguments: json!({"path":"a"}),
        });
        let mut t = Message::text(2, Role::Tool, "result");
        t.tool_call_id = Some("c1".into());
        t.name = Some("read".into());
        let body = private_tool_body(&h, a, t, "private continuation");
        assert!(body["messages"][0]["tool_calls"][0]["function"]["arguments"].is_object());
        assert_eq!(body["messages"][1]["tool_name"], "read");
        assert_eq!(body["messages"][0]["thinking"], "private continuation");
    }
}
