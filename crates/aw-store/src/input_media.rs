//! Recover options bound to a private Actor Input under its original receipt.
use crate::{
    actor_admission::{authorize_input_options, web_input_fact_in, writer_guard},
    branch_in, context, db, InputAdmissionState, SessionStore,
};
use aw_agent_core::{Error, PrincipalId, Result, TurnOptions, TurnStart};
use rusqlite::params;
use sha2::{Digest, Sha256};
#[cfg(feature = "prompt-image")]
use {
    crate::WebPartDescriptor,
    aw_agent_core::{PromptMedia, PromptPart},
};

#[cfg(feature = "prompt-image")]
fn describe(part: &PromptPart) -> (WebPartDescriptor, &[u8]) {
    match part {
        PromptPart::Text(text) => (
            WebPartDescriptor::Text {
                bytes: text.len(),
                sha256: format!("{:x}", Sha256::digest(text.as_bytes())),
            },
            text.as_bytes(),
        ),
        PromptPart::Media(media) => (
            WebPartDescriptor::Media {
                mime_type: media.mime_type().into(),
                bytes: media.bytes().len(),
                sha256: media.descriptor().sha256_hex(),
            },
            media.bytes(),
        ),
    }
}

#[cfg(feature = "prompt-image")]
pub(super) fn bind<'a>(
    parts: &'a [PromptPart],
    admitted_digest: &str,
) -> Result<Vec<(WebPartDescriptor, &'a [u8])>> {
    if parts.is_empty() {
        return Ok(Vec::new());
    }
    TurnOptions::validate_ordered_parts(parts, "")?;
    if !parts
        .iter()
        .any(|part| matches!(part, PromptPart::Media(_)))
    {
        return Err(Error::Denied("ordered web Input requires media"));
    }
    let projected = TurnOptions::project_input_parts(parts);
    if format!("{:x}", Sha256::digest(projected.as_bytes())) != admitted_digest {
        return Err(Error::Denied(
            "original Input parts differ from the admitted prompt",
        ));
    }
    Ok(parts.iter().map(describe).collect())
}

impl SessionStore {
    /// Read under the current owner, writer, branch, model and disclosure fences.
    /// A settled or ambiguous Input grants no replay.
    pub(crate) fn web_input_options_for_dispatch(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch_id: &str,
        receipt: u64,
        start: &TurnStart,
    ) -> Result<TurnOptions> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let fact = web_input_fact_in(&tx, session, receipt)?
            .ok_or(Error::Denied("missing original Actor Input"))?;
        let binding = fact
            .web
            .ok_or(Error::Denied("missing original web receipt"))?;
        if !binding.has_turn_options() {
            return Ok(TurnOptions::default());
        }
        if fact.state != InputAdmissionState::Dispatching
            || binding.identity != start.identity
            || *owner != start.identity.actor
            || fact.admission.turn_id != start.turn_id
            || fact.admission.session_id != session
            || fact.admission.branch_id != branch_id
            || fact.admission.payload_sha256
                != format!("{:x}", Sha256::digest(start.prompt.as_bytes()))
        {
            return Err(Error::Denied(
                "original options are outside this Actor dispatch",
            ));
        }
        writer_guard(&tx, owner, &fact.admission, true)?;
        authorize_input_options(&tx, session, owner)?;
        let branch = branch_in(&tx, session, &fact.admission.branch_id)?;
        context::authorize_model_context(&tx, session, &branch, &start.identity)?;
        #[cfg(feature = "structured-output")]
        let schema = binding
            .output_schema_sha256
            .as_deref()
            .map(|pin| read_schema_json(&tx, owner, session, receipt).map(|json| (pin, json)))
            .transpose()?;
        #[cfg(not(feature = "structured-output"))]
        if binding.output_schema_sha256.is_some() {
            return Err(Error::Denied(
                "structured output is unavailable in this build",
            ));
        }
        #[cfg(feature = "prompt-image")]
        let contents = if binding.parts.is_empty() {
            Vec::new()
        } else {
            read_contents(&tx, receipt, &binding.parts)?
        };
        #[cfg(not(feature = "prompt-image"))]
        if !binding.parts.is_empty() {
            return Err(Error::Denied("Input media is unavailable in this build"));
        }
        drop(tx);
        drop(c);
        // Schema compilation and media validation run outside the Store lock.
        let mut options = TurnOptions::default();
        #[cfg(feature = "structured-output")]
        if let Some((pin, json)) = schema {
            options.output_schema = Some(compile_pinned_schema(&json, pin)?);
        }
        #[cfg(feature = "prompt-image")]
        if !contents.is_empty() {
            options.parts = decode_parts(binding.parts, contents)?;
        }
        Ok(options)
    }
}

#[cfg(feature = "structured-output")]
pub(super) fn read_schema_json(
    c: &rusqlite::Connection,
    owner: &PrincipalId,
    session: &str,
    receipt: u64,
) -> Result<String> {
    db(c.query_row(
        "SELECT json_extract(data_json,'$.schema_json') FROM audit
         WHERE session_id=?1 AND actor=?2 AND action=?3 AND json_extract(data_json,'$.receipt')=?4
         ORDER BY seq DESC LIMIT 1",
        params![
            session,
            owner.as_str(),
            crate::actor_admission::OUTPUT_SCHEMA_ACTION,
            receipt
        ],
        |row| row.get(0),
    ))
}

#[cfg(feature = "structured-output")]
pub(super) fn compile_pinned_schema(json: &str, pin: &str) -> Result<aw_agent_core::OutputSchema> {
    if format!("{:x}", Sha256::digest(json.as_bytes())) != pin {
        return Err(Error::Storage(
            "original answer schema differs from its Input",
        ));
    }
    aw_agent_core::OutputSchema::from_slice(json.as_bytes())
}

#[cfg(feature = "prompt-image")]
fn decode_parts(
    descriptors: Vec<WebPartDescriptor>,
    contents: Vec<Vec<u8>>,
) -> Result<Vec<PromptPart>> {
    descriptors
        .into_iter()
        .zip(contents)
        .map(|(expected, bytes)| {
            let part = match &expected {
                WebPartDescriptor::Text { .. } => PromptPart::Text(
                    String::from_utf8(bytes)
                        .map_err(|_| Error::Storage("invalid original Input text"))?,
                ),
                WebPartDescriptor::Media { .. } => {
                    PromptPart::Media(PromptMedia::from_bytes(bytes).map_err(|_| {
                        Error::Denied("original media is invalid or unsupported in this build")
                    })?)
                }
            };
            if describe(&part).0 != expected {
                return Err(Error::Storage(
                    "original Input content differs from its descriptor",
                ));
            }
            Ok(part)
        })
        .collect()
}

#[cfg(feature = "prompt-image")]
fn read_contents(
    c: &rusqlite::Connection,
    receipt: u64,
    descriptors: &[WebPartDescriptor],
) -> Result<Vec<Vec<u8>>> {
    if descriptors.len() > TurnOptions::MAX_INPUT_PARTS {
        return Err(Error::Storage("too many stored Input parts"));
    }
    let mut query = db(c.prepare(
        "SELECT position,content FROM web_input_parts WHERE receipt=?1 ORDER BY position",
    ))?;
    let mut rows = db(query.query(params![receipt]))?;
    let mut result = Vec::with_capacity(descriptors.len());
    let mut total = 0usize;
    for (index, desc) in descriptors.iter().enumerate() {
        let expected = match desc {
            WebPartDescriptor::Text { bytes, .. } | WebPartDescriptor::Media { bytes, .. } => {
                *bytes
            }
        };
        total = total.saturating_add(expected);
        if total > TurnOptions::MAX_MEDIA_BYTES + aw_agent_core::limits::MAX_PROMPT_BYTES {
            return Err(Error::Limit("stored Input exceeds prompt bounds"));
        }
        let row = db(rows.next())?.ok_or(Error::Storage("missing original Input content"))?;
        let value = db(row.get_ref(1))?
            .as_blob()
            .map_err(|_| Error::Storage("invalid original Input content"))?;
        if db(row.get::<_, usize>(0))? != index || value.len() != expected {
            return Err(Error::Storage(
                "unordered or incomplete original Input content",
            ));
        }
        result.push(value.to_vec());
    }
    if db(rows.next())?.is_some() {
        return Err(Error::Storage("unbound original Input content"));
    }
    Ok(result)
}
