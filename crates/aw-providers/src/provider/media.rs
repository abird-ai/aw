//! Native user-message parts. Media stays on its original projected message.
#[cfg(feature = "http")]
use super::UserParts;
use crate::config::{Adapter, Dialect, PromptFormat, Protocol};
use aw_agent_core::{Error, InputDescriptor, Result};
#[cfg(feature = "http")]
use aw_agent_core::{Message, PromptPart, TurnOptions};
#[cfg(feature = "http")]
use base64::{engine::general_purpose::STANDARD, Engine};
#[cfg(feature = "http")]
use serde_json::{json, Value};

enum Encoding {
    ResponsesImage,
    ChatImage,
    AnthropicImage,
    OllamaImage,
    ChatVideo,
    ResponsesVideo,
    InputAudio(#[cfg_attr(not(feature = "http"), allow(dead_code))] &'static str),
    AudioString,
    GeminiInline,
}

impl Encoding {
    fn select(adapter: Adapter, mime: &str, bytes: usize) -> Result<Self> {
        let image = matches!(
            mime,
            "image/png" | "image/jpeg" | "image/webp" | "image/gif"
        );
        let router = adapter.dialect == Dialect::Openrouter;
        let input_audio = router || adapter.protocol == Protocol::Chat;
        match (adapter.protocol, mime) {
            (Protocol::Responses, _) if image => Ok(Self::ResponsesImage),
            (Protocol::Chat, _) if image => Ok(Self::ChatImage),
            (Protocol::Ollama, "image/png" | "image/jpeg") => Ok(Self::OllamaImage),
            (Protocol::Messages, _) if image => {
                // Direct Messages API limit is measured after base64 encoding.
                if bytes.div_ceil(3) > 10 * 1024 * 1024 / 4 {
                    return Err(Error::Limit(
                        "Anthropic image exceeds 10 MiB of base64 data",
                    ));
                }
                Ok(Self::AnthropicImage)
            }
            (Protocol::Chat, "audio/wav" | "audio/mpeg")
                if adapter.prompt == PromptFormat::Base64Audio =>
            {
                Ok(Self::AudioString)
            }
            (_, "audio/wav") if input_audio => Ok(Self::InputAudio("wav")),
            (_, "audio/mpeg") if input_audio => Ok(Self::InputAudio("mp3")),
            (Protocol::Chat, "audio/ogg") if router => Ok(Self::InputAudio("ogg")),
            (Protocol::Chat, "audio/flac") if router => Ok(Self::InputAudio("flac")),
            (Protocol::Chat, "audio/mp4") if router => Ok(Self::InputAudio("m4a")),
            (Protocol::Chat, "audio/webm") if router => Ok(Self::InputAudio("webm")),
            (Protocol::Chat, "video/mp4" | "video/webm") if router => Ok(Self::ChatVideo),
            (Protocol::Responses, "video/mp4" | "video/webm") if router => Ok(Self::ResponsesVideo),
            (
                Protocol::Gemini,
                "image/png" | "image/jpeg" | "image/webp" | "audio/wav" | "audio/mpeg"
                | "audio/ogg" | "audio/flac" | "audio/webm" | "audio/mp4" | "video/mp4"
                | "video/webm",
            ) => Ok(Self::GeminiInline),
            _ if router => Err(Error::Unavailable(
                "this media type is unavailable on the selected OpenRouter API",
            )),
            (Protocol::Responses | Protocol::Messages, _) => Err(Error::Unavailable(
                "this adapter accepts only static PNG, JPEG, GIF or WebP prompt images",
            )),
            (Protocol::Chat, _) => Err(Error::Unavailable(
                "Chat Completions accepts static images or WAV/MP3 prompt audio",
            )),
            (Protocol::Gemini, _) => Err(Error::Unavailable(
                "this media type is unavailable on the native Gemini adapter",
            )),
            (Protocol::Ollama, _) => Err(Error::Unavailable(
                "native Ollama accepts only static PNG or JPEG images",
            )),
        }
    }

    #[cfg(feature = "http")]
    fn encode(&self, mime: &str, bytes: &[u8]) -> Value {
        let data_url = || {
            let mut url = format!("data:{mime};base64,");
            url.reserve_exact(bytes.len().div_ceil(3) * 4);
            STANDARD.encode_string(bytes, &mut url);
            Value::String(url)
        };
        match self {
            Self::ResponsesImage => {
                let mut part = json!({"type":"input_image","detail":"auto"});
                part["image_url"] = data_url();
                part
            }
            Self::ChatImage => {
                let mut part = json!({"type":"image_url","image_url":{"detail":"auto"}});
                part["image_url"]["url"] = data_url();
                part
            }
            Self::ChatVideo => {
                let mut part = json!({"type":"video_url"});
                part["video_url"]["url"] = data_url();
                part
            }
            Self::ResponsesVideo => {
                let mut part = json!({"type":"input_video"});
                part["video_url"] = data_url();
                part
            }
            Self::OllamaImage => STANDARD.encode(bytes).into(),
            Self::AnthropicImage => {
                let mut part = json!({"type":"image","source":{"type":"base64","media_type":mime}});
                part["source"]["data"] = STANDARD.encode(bytes).into();
                part
            }
            Self::AudioString => json!({"type":"input_audio","input_audio":STANDARD.encode(bytes)}),
            Self::InputAudio(format) => {
                let mut part = json!({"type":"input_audio","input_audio":{"format":format}});
                part["input_audio"]["data"] = STANDARD.encode(bytes).into();
                part
            }
            Self::GeminiInline => {
                let mut part = json!({"inlineData":{"mimeType":mime}});
                part["inlineData"]["data"] = STANDARD.encode(bytes).into();
                part
            }
        }
    }
}

pub(super) fn validate(
    adapter: Adapter,
    inputs: impl Iterator<Item = InputDescriptor>,
) -> Result<()> {
    if adapter.prompt == PromptFormat::TextOnly {
        return Err(Error::Unavailable(
            "selected provider adapter requires a plain text prompt",
        ));
    }
    for (index, part) in inputs.enumerate() {
        match part {
            InputDescriptor::Media { mime, bytes } => {
                Encoding::select(adapter, mime, bytes)?;
            }
            InputDescriptor::Text if adapter.protocol == Protocol::Ollama && index != 0 => {
                return Err(Error::Unavailable(
                    "native Ollama accepts at most one text part before the images",
                ));
            }
            InputDescriptor::Text => {}
        }
    }
    Ok(())
}

#[cfg(feature = "http")]
pub(super) fn user_parts(
    adapter: Adapter,
    messages: &[Message],
    turn_id: u64,
    options: &TurnOptions,
) -> Result<UserParts> {
    let message = options.projected_user_message(turn_id, messages)?;
    let mut entry = json!({"role":"user"});
    let mut blocks = Vec::with_capacity(options.parts.len().max(2));
    let mut add_text = |blocks: &mut Vec<Value>, text: &str| match adapter.protocol {
        Protocol::Ollama => entry["content"] = text.into(),
        Protocol::Gemini => blocks.push(json!({"text":text})),
        Protocol::Responses => blocks.push(json!({"type":"input_text","text":text})),
        Protocol::Chat | Protocol::Messages => blocks.push(json!({"type":"text","text":text})),
    };
    let encode = |mime: &str, bytes: &[u8]| -> Result<Value> {
        Ok(Encoding::select(adapter, mime, bytes.len())?.encode(mime, bytes))
    };
    if let Some(image) = &options.image {
        add_text(&mut blocks, &message.content);
        blocks.push(encode("image/png", image.bytes())?);
    } else {
        for part in &options.parts {
            match part {
                PromptPart::Text(text) => add_text(&mut blocks, text),
                PromptPart::Media(media) => blocks.push(encode(media.mime_type(), media.bytes())?),
            }
        }
    }
    match adapter.protocol {
        Protocol::Ollama => {
            if entry.get("content").is_none() {
                entry["content"] = "".into();
            }
            if !blocks.is_empty() {
                entry["images"] = Value::Array(blocks);
            }
        }
        Protocol::Gemini => entry["parts"] = Value::Array(blocks),
        _ => entry["content"] = Value::Array(blocks),
    }
    Ok(UserParts {
        message_id: message.id,
        entry,
    })
}

#[cfg(feature = "http")]
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::builtins, HttpProvider};
    use aw_agent_core::{ModelIntent, PromptMedia, Provider, Role};
    use std::time::Duration;

    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGNgAAAAAgABSK+kcQAAAABJRU5ErkJggg==";
    const WHITE: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGP4DwABAQEAsTj2FAAAAABJRU5ErkJggg==";

    fn image(png: &str) -> PromptPart {
        PromptPart::Media(PromptMedia::from_bytes(STANDARD.decode(png).unwrap()).unwrap())
    }

    #[cfg(feature = "prompt-media")]
    #[test]
    fn router_chat_audio_formats_do_not_extend_responses_or_generic_chat() {
        let profiles = builtins();
        for (mime, format) in [
            ("audio/ogg", "ogg"),
            ("audio/flac", "flac"),
            ("audio/mp4", "m4a"),
            ("audio/webm", "webm"),
        ] {
            let select = |name: &str| Encoding::select(profiles[name].adapter(), mime, 0);
            let part = select("openrouter").unwrap().encode(mime, b"sample");
            assert_eq!(part["input_audio"]["format"], format);
            for name in ["openrouter-responses", "openai"] {
                assert!(select(name).is_err());
            }
        }
    }

    #[test]
    fn ollama_preserves_image_order_and_checks_the_projected_prompt() -> Result<()> {
        let mut profile = builtins().remove("ollama").unwrap();
        let caps = profile.resolve_capabilities("vision");
        assert_eq!(caps.image_input, None);
        assert_eq!(caps.audio_input, Some(false));
        assert_eq!(caps.video_input, Some(false));
        profile
            .model_capabilities
            .entry("text".into())
            .or_default()
            .image_input = Some(false);
        let mut options = TurnOptions {
            parts: vec![image(PNG), image(WHITE)],
            ..Default::default()
        };
        profile.validate_model_options("vision", &options)?;
        assert!(profile.validate_model_options("text", &options).is_err());
        let provider = HttpProvider::new(profile.clone(), Duration::from_secs(1))?;
        provider.preflight(ModelIntent::new("vision", &options))?;
        assert!(provider
            .preflight(ModelIntent::new("text", &options))
            .is_err());
        assert!(builtins()["ollama-cloud"]
            .validate_turn_options(&options)
            .is_err());
        let mut messages = [Message::text(
            1024,
            Role::User,
            TurnOptions::project_input_parts(&options.parts),
        )];
        let input = user_parts(profile.adapter(), &messages, 1, &options)?;
        assert_eq!(
            input.entry,
            json!({"role":"user","content":"","images":[PNG, WHITE]})
        );
        messages[0].content = "changed".into();
        assert!(user_parts(profile.adapter(), &messages, 1, &options).is_err());
        options.parts.insert(1, PromptPart::Text("between".into()));
        assert!(profile.validate_turn_options(&options).is_err());
        Ok(())
    }

    #[test]
    fn same_mime_does_not_authorize_replay_on_a_different_image() -> Result<()> {
        use super::super::Continuation;
        use aw_agent_core::{Agent, AgentOptions, InvocationContext, ModelReply, ToolCall};
        let profile = builtins().remove("ollama").unwrap();
        let http = HttpProvider::new(profile.clone(), Duration::from_secs(1))?;
        let agent = Agent::builder()
            .model(
                std::sync::Arc::new(http),
                AgentOptions::new("work", "fixture"),
            )
            .build()?;
        let context = InvocationContext {
            identity: agent.default_selection()?.identity().clone(),
            turn_id: 1,
            ordinal: 1,
            purpose: Default::default(),
            scope: None,
        };
        let contract = profile.resolve_model("fixture")?;
        let scope = |png, messages: &[Message]| {
            let options = TurnOptions {
                parts: vec![image(png)],
                ..Default::default()
            };
            Continuation::new(
                &profile,
                "fixture",
                contract,
                Some((&context, &options)),
                messages,
            )
        };
        let mut messages = vec![Message::text(1024, Role::User, "[attachment image/png]")];
        let mut reply = ModelReply::calls(
            vec![ToolCall {
                id: "a".into(),
                name: "read".into(),
                arguments: json!({}),
            }],
            Default::default(),
        )
        .unwrap();
        reply.provider_context = Some("private fixture".into());
        scope(PNG, &messages)?.bind(&mut reply)?;
        let mut assistant = Message::text(1025, Role::Assistant, "");
        assistant.tool_calls = reply.tool_calls().to_vec();
        assistant.provider_context = reply.provider_context;
        messages.push(assistant);
        let replay = |png| Continuation::replay(Some(&scope(png, &messages)?), 1, &messages[1]);
        assert_eq!(replay(PNG)?, Some("private fixture"));
        assert!(replay(WHITE).is_err());
        Ok(())
    }

    #[test]
    fn anthropic_attaches_ordered_blocks_only_to_the_original_projected_prompt() {
        let profile = builtins().remove("anthropic").unwrap();
        let provider = HttpProvider::new(profile, Duration::from_secs(1)).unwrap();
        let options = TurnOptions {
            parts: vec![image(PNG), PromptPart::Text("caption".into())],
            ..Default::default()
        };
        let mut messages = [
            Message::text(1024, Role::User, "previous"),
            Message::text(2048, Role::User, "[attachment image/png]\ncaption"),
        ];
        let parts = user_parts(provider.adapter, &messages, 2, &options).unwrap();
        let body = provider
            .request_body(&messages, "fixture", &[], Some(parts), None)
            .unwrap();
        assert_eq!(
            body["messages"][0]["content"],
            json!([{"type":"text","text":"previous"}])
        );
        assert_eq!(
            body["messages"][1]["content"],
            json!([
                {"type":"image","source":{"type":"base64","media_type":"image/png","data":PNG}},
                {"type":"text","text":"caption"},
            ])
        );
        messages[1].content = "redacted".into();
        assert!(matches!(
            user_parts(provider.adapter, &messages, 2, &options),
            Err(Error::BeforeDispatch(_))
        ));
    }
}
