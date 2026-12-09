//! Native user-message parts. Media stays on its original projected message.
use super::UserParts;
use crate::config::ProviderKind;
use aw_agent_core::{Error, Message, PromptPart, Result, TurnOptions};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

enum Encoding {
    ResponsesImage,
    ChatImage,
    AnthropicImage,
    ChatAudio(&'static str),
    GeminiInline,
}

impl Encoding {
    fn select(kind: ProviderKind, mime: &str, bytes: &[u8]) -> Result<Self> {
        let image = matches!(
            mime,
            "image/png" | "image/jpeg" | "image/webp" | "image/gif"
        );
        match (kind, mime) {
            (ProviderKind::OpenaiResponses, _) if image => Ok(Self::ResponsesImage),
            (ProviderKind::Openai, _) if image => Ok(Self::ChatImage),
            (ProviderKind::Anthropic, _) if image => {
                // Direct Messages API limit is measured after base64 encoding.
                if bytes.len().div_ceil(3) * 4 > 10 * 1024 * 1024 {
                    return Err(Error::Limit(
                        "Anthropic image exceeds 10 MiB of base64 data",
                    ));
                }
                Ok(Self::AnthropicImage)
            }
            (ProviderKind::Openai, "audio/wav") => Ok(Self::ChatAudio("wav")),
            (ProviderKind::Openai, "audio/mpeg") => Ok(Self::ChatAudio("mp3")),
            (
                ProviderKind::Gemini,
                "image/png" | "image/jpeg" | "image/webp" | "audio/wav" | "audio/mpeg"
                | "audio/ogg" | "audio/flac" | "audio/webm" | "audio/mp4" | "video/mp4"
                | "video/webm",
            ) => Ok(Self::GeminiInline),
            (ProviderKind::OpenaiResponses | ProviderKind::Anthropic, _) => {
                Err(Error::Unavailable(
                    "this adapter accepts only static PNG, JPEG, GIF or WebP prompt images",
                ))
            }
            (ProviderKind::Openai, _) => Err(Error::Unavailable(
                "Chat Completions accepts static images or WAV/MP3 prompt audio",
            )),
            (ProviderKind::Gemini, _) => Err(Error::Unavailable(
                "this media type is unavailable on the native Gemini adapter",
            )),
            (ProviderKind::Ollama, _) => Err(Error::Unavailable(
                "native Ollama cannot encode ordered prompt parts",
            )),
        }
    }

    fn encode(&self, mime: &str, bytes: &[u8]) -> Value {
        match self {
            Self::ResponsesImage | Self::ChatImage => {
                let mut url = format!("data:{mime};base64,");
                url.reserve_exact(bytes.len().div_ceil(3) * 4);
                STANDARD.encode_string(bytes, &mut url);
                if matches!(self, Self::ResponsesImage) {
                    let mut part = json!({"type":"input_image","detail":"auto"});
                    part["image_url"] = url.into();
                    part
                } else {
                    let mut part = json!({"type":"image_url","image_url":{"detail":"auto"}});
                    part["image_url"]["url"] = url.into();
                    part
                }
            }
            Self::AnthropicImage => {
                let mut part = json!({"type":"image","source":{"type":"base64","media_type":mime}});
                part["source"]["data"] = STANDARD.encode(bytes).into();
                part
            }
            Self::ChatAudio(format) => {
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

pub(super) fn validate(kind: ProviderKind, options: &TurnOptions) -> Result<()> {
    if !matches!(
        kind,
        ProviderKind::Openai
            | ProviderKind::OpenaiResponses
            | ProviderKind::Gemini
            | ProviderKind::Anthropic
    ) {
        return Err(Error::Unavailable(
            "selected provider adapter cannot send ordered prompt parts",
        ));
    }
    if let Some(image) = &options.image {
        Encoding::select(kind, "image/png", image.bytes())?;
    }
    for part in &options.parts {
        if let PromptPart::Media(media) = part {
            Encoding::select(kind, media.mime_type(), media.bytes())?;
        }
    }
    Ok(())
}

fn text_part(kind: ProviderKind, text: &str) -> Value {
    match kind {
        ProviderKind::Gemini => json!({"text":text}),
        ProviderKind::OpenaiResponses => json!({"type":"input_text","text":text}),
        ProviderKind::Openai | ProviderKind::Anthropic => json!({"type":"text","text":text}),
        _ => unreachable!("validated media profile"),
    }
}

pub(super) fn user_parts(
    kind: ProviderKind,
    messages: &[Message],
    turn_id: u64,
    options: &TurnOptions,
) -> Result<UserParts> {
    let message = options.projected_user_message(turn_id, messages)?;
    let content = if let Some(image) = &options.image {
        vec![
            text_part(kind, &message.content),
            Encoding::select(kind, "image/png", image.bytes())?.encode("image/png", image.bytes()),
        ]
    } else {
        options
            .parts
            .iter()
            .map(|part| match part {
                PromptPart::Text(text) => Ok(text_part(kind, text)),
                PromptPart::Media(media) => {
                    let mime = media.mime_type();
                    Ok(Encoding::select(kind, mime, media.bytes())?.encode(mime, media.bytes()))
                }
            })
            .collect::<Result<_>>()?
    };
    Ok(UserParts {
        message_id: message.id,
        content,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::builtins, HttpProvider};
    use aw_agent_core::{PromptMedia, Role};
    use std::time::Duration;

    #[test]
    fn anthropic_attaches_ordered_blocks_only_to_the_original_projected_prompt() {
        const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGNgAAAAAgABSK+kcQAAAABJRU5ErkJggg==";
        let profile = builtins().remove("anthropic").unwrap();
        let provider = HttpProvider::new(profile, Duration::from_secs(1)).unwrap();
        let options = TurnOptions {
            parts: vec![
                PromptPart::Media(PromptMedia::from_bytes(STANDARD.decode(PNG).unwrap()).unwrap()),
                PromptPart::Text("caption".into()),
            ],
            ..Default::default()
        };
        let mut messages = [
            Message::text(1024, Role::User, "previous"),
            Message::text(2048, Role::User, "[attachment image/png]\ncaption"),
        ];
        let parts = user_parts(ProviderKind::Anthropic, &messages, 2, &options).unwrap();
        let body = provider
            .request_body(&messages, "fixture", &[], Some(parts))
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
            user_parts(ProviderKind::Anthropic, &messages, 2, &options),
            Err(Error::BeforeDispatch(_))
        ));
    }
}
