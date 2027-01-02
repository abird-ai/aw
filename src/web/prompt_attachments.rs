//! Decode the browser's bounded attachment list into the ordinary Agent input.
use super::*;
use aw_agent_core::{Input, Intent, PromptMedia, PromptPart, TurnOptions};
use base64::{engine::general_purpose::STANDARD, Engine};

pub(super) fn bounded<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> std::result::Result<Vec<String>, D::Error> {
    aw_tools::mutation::bounded_array::<D, String, { TurnOptions::MAX_INPUT_PARTS }>(
        de,
        "prompt",
        "attachments",
    )
}

pub(super) fn prepare(
    command: &mut PromptCommand,
    options: &mut TurnOptions,
    text_fingerprint: [u8; 32],
) -> ApiResult<[u8; 32]> {
    let count = command.attachments.len() + usize::from(!command.prompt.is_empty());
    if count > TurnOptions::MAX_INPUT_PARTS {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too many prompt parts",
        ));
    }
    let mut parts = Vec::with_capacity(count);
    if !command.prompt.is_empty() {
        parts.push(PromptPart::Text(std::mem::take(&mut command.prompt)));
    }
    let mut remaining = TurnOptions::MAX_MEDIA_BYTES;
    let mut fingerprint = Sha256::new();
    fingerprint.update(b"aw.web.prompt.attachments.v1\0");
    fingerprint.update(text_fingerprint);
    for encoded in std::mem::take(&mut command.attachments) {
        let too_large = || ApiError(StatusCode::PAYLOAD_TOO_LARGE, "prompt media exceed 32 MiB");
        if encoded.len() > remaining.div_ceil(3) * 4 {
            return Err(too_large());
        }
        let bytes = STANDARD
            .decode(encoded)
            .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid base64 prompt attachment"))?;
        remaining = remaining.checked_sub(bytes.len()).ok_or_else(too_large)?;
        let media = PromptMedia::from_bytes(bytes).map_err(|_| {
            ApiError(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid, oversized or unsupported media",
            )
        })?;
        fingerprint.update(media.mime_type().as_bytes());
        fingerprint.update([0]);
        fingerprint.update(media.descriptor().sha256);
        parts.push(PromptPart::Media(media));
    }
    command.prompt = Input::from_parts(Intent::Followup { after: None }, parts)
        .and_then(|input| input.bind_immediate(options))
        .map_err(api_error)?;
    if command.prompt.len() > aw_agent_kernel::message::MAX_PAYLOAD_BYTES {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "attachment caption exceeds Actor Input limit",
        ));
    }
    Ok(fingerprint.finalize().into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Download {
    request_id: String,
    part_index: usize,
}

pub(super) async fn download(
    Extension(app): Extension<AppState>,
    Json(request): Json<Download>,
) -> ApiResult<Response> {
    validate_prompt_id(&request.request_id)?;
    let store = current_store(&app)?;
    let actor = app.0.session.actor.clone();
    let (descriptor, bytes) =
        store_work(move || store.web_attachment(&actor, &request.request_id, request.part_index))
            .await?;
    let aw_store::WebPartDescriptor::Media { mime_type, .. } = descriptor else {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "expected a media attachment",
        ));
    };
    if !auth_alive(&app) {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "session expired before attachment download",
        ));
    }
    let mime = HeaderValue::from_str(&mime_type).map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "invalid stored media type",
        )
    })?;
    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (
                header::CONTENT_DISPOSITION,
                HeaderValue::from_static("attachment"),
            ),
        ],
        bytes,
    )
        .into_response())
}
