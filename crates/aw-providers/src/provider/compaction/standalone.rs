//! Explicit paid operation. Journal facts separately; only the original
//! executor retains the private result. Never replay a lost request.
use super::{capture, Mode, Phase, ResponsesSession, State};
use crate::{config::destination_fingerprint, Error, Result};
use aw_agent_core::{Agent, InvocationIdentity, InvocationScope, JournalFuture, Usage};
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CompactIntent {
    pub operation_id: String,
    pub scope: InvocationScope,
    pub owner_incarnation: Option<String>,
    pub identity: InvocationIdentity,
    pub destination: String,
    pub source_turn: u64,
    pub source_ordinal: u32,
    pub source_sha256: [u8; 32],
    pub request_sha256: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CompactReceipt {
    pub intent: CompactIntent,
    pub response_id: String,
    pub usage: Usage,
    pub output_sha256: [u8; 32],
}

/// Trusted owner port. No production storage backend is implicitly selected.
/// Reserve the exact authorized source and operation durably before returning
/// from begin. Reject duplicates and unsettled predecessors. Retain the
/// reservation through publication, including over await points.
pub trait CompactJournal: Send + Sync {
    fn begin<'a>(&'a self, intent: &'a CompactIntent) -> JournalFuture<'a, ()>;
    /// Revalidate the held source, writer epoch, disclosure and paid authority.
    fn check(&self, intent: &CompactIntent) -> Result<()>;
    /// Idempotent for an identical receipt. Record even after revocation.
    fn finish<'a>(&'a self, receipt: &'a CompactReceipt) -> JournalFuture<'a, ()>;
}

pub(super) struct Paid {
    receipt: CompactReceipt,
    items: Vec<Value>,
    settled: bool,
}

impl ResponsesSession {
    fn journal(&self) -> Result<&dyn CompactJournal> {
        match &self.mode {
            Mode::Standalone { journal } => Ok(journal.as_ref()),
            Mode::InBand { .. } => Err(Error::Denied("standalone compaction not enabled")),
        }
    }

    /// Reserve and execute once. No automatic application, even on success.
    pub async fn compact(&self, agent: &Agent, operation_id: &str) -> Result<CompactReceipt> {
        let journal = self.journal()?;
        if operation_id.is_empty()
            || operation_id.len() > 128
            || !operation_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
        {
            return Err(Error::Config("invalid compaction operation ID".into()));
        }
        let mut state = self.state()?;
        if !matches!(state.phase, Phase::Ready) {
            return Err(Error::Conflict(
                "Responses window is not ready for compaction",
            ));
        }
        self.check_agent(agent, &state)?;
        let window = state.window.as_ref().expect("checked source");
        if window.compacted {
            return Err(Error::Conflict("already compacted this source"));
        }
        let http = self.http.client()?;
        let identity = self.selection.identity();
        let model = &identity.model;
        let mut body = json!({"model":model,"input":window.items});
        if let Some(text) = &window.instructions {
            body["instructions"] = json!(text);
        }
        let bytes = aw_agent_core::limits::bounded_json(
            &body,
            capture::MAX_WINDOW + aw_agent_core::limits::MAX_CONTEXT_BYTES,
        )
        .map_err(|_| Error::Limit("compact request too large"))?;
        drop(body);
        let intent = CompactIntent {
            operation_id: operation_id.to_owned(),
            scope: self.scope.clone(),
            owner_incarnation: self.owner.clone(),
            identity: identity.clone(),
            destination: destination_fingerprint(&http.profile)?,
            source_turn: window.context.turn_id,
            source_ordinal: window.context.ordinal,
            source_sha256: state.cut,
            request_sha256: Sha256::digest(&bytes).into(),
        };
        let mut url = http.profile.inference_endpoint(model)?;
        url.path_segments_mut()
            .map_err(|_| Error::Config("invalid Responses URL".into()))?
            .push("compact");
        let request = http
            .client
            .post(url)
            .timeout(http.idle_timeout)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(bytes);
        let request = http.adapter.inference_headers(request, true, false)?;

        // From reservation onward, cancellation or uncertainty fences the
        // Session. Only a known paid result can proceed to settlement.
        state.phase = Phase::Unconfirmed;
        journal.begin(&intent).await?;
        self.check_agent(agent, &state)?;
        let selected = http.selected_key().await?;
        let key = selected
            .as_ref()
            .or(http.credential.as_ref())
            .map(|k| k.as_str());
        let request = http.adapter.authorize_http(request, key)?;
        let mut attempt = http.meter.as_ref().map(|meter| {
            let mut pending = meter.prepare(&http.profile, model, None, key);
            pending.compact(&intent);
            pending
        });
        if let Some(a) = &attempt {
            a.check()?;
        }
        journal.check(&intent)?;
        self.check_agent(agent, &state)?;
        drop(selected);
        let response = crate::metering::send(request, attempt.as_mut())
            .await
            .map_err(crate::transport)?;
        let response = read(response).await?;
        if let Some(a) = &mut attempt {
            a.observation().openai(&response, "", true);
        }
        if response["object"] != "response.compaction"
            || !response["error"].is_null()
            || response.get("model").is_some_and(|m| m != model)
        {
            return Err(Error::Protocol("invalid standalone compaction response"));
        }
        let id = response["id"]
            .as_str()
            .filter(|s| !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))
            .ok_or(Error::Protocol("invalid compact response ID"))?;
        let items = capture::output(&response, None)?;
        let usage = Usage {
            input_tokens: response["usage"]["input_tokens"].as_u64(),
            output_tokens: response["usage"]["output_tokens"].as_u64(),
        };
        let mut digest = Sha256::new();
        serde_json::to_writer(&mut digest, items)
            .map_err(|_| Error::Protocol("invalid compact response"))?;
        let receipt = CompactReceipt {
            intent,
            response_id: id.to_owned(),
            usage,
            output_sha256: digest.finalize().into(),
        };
        // No await, notification or grant check between validation and custody.
        state.phase = Phase::Paid(Box::new(Paid {
            receipt: receipt.clone(),
            items: items.to_vec(),
            settled: false,
        }));
        if let Some(mut a) = attempt {
            a.terminal(&receipt.usage);
        }
        Self::settle(journal, &mut state).await
    }

    /// Inspect after loss of the caller's reply. Never returns encrypted items.
    pub fn pending_receipt(&self) -> Result<Option<CompactReceipt>> {
        Ok(match &self.state()?.phase {
            Phase::Paid(paid) => Some(paid.receipt.clone()),
            _ => None,
        })
    }

    pub async fn retry_settlement(&self) -> Result<CompactReceipt> {
        let mut state = self.state()?;
        Self::settle(self.journal()?, &mut state).await
    }

    async fn settle(journal: &dyn CompactJournal, state: &mut State) -> Result<CompactReceipt> {
        let Phase::Paid(paid) = &mut state.phase else {
            return Err(Error::Conflict("no paid result to settle"));
        };
        if !paid.settled {
            journal.finish(&paid.receipt).await?;
            paid.settled = true;
        }
        Ok(paid.receipt.clone())
    }

    /// Local compare-and-swap under the original owner's source reservation.
    /// A stale caller cannot replace or consume the retained paid window.
    pub fn apply_compaction(&self, agent: &Agent, receipt: &CompactReceipt) -> Result<()> {
        let mut state = self.state()?;
        let Phase::Paid(paid) = &state.phase else {
            return Err(Error::Conflict("no pending compact window"));
        };
        if !paid.settled || &paid.receipt != receipt || state.cut != receipt.intent.source_sha256 {
            return Err(Error::Conflict("compact receipt or source mismatch"));
        }
        self.check_agent(agent, &state)?;
        // Retained calls are history, not proposals. Reject the whole swap,
        // keeping the settled result in custody rather than pruning it.
        if paid.items.iter().any(|item| {
            matches!(
                item["type"].as_str(),
                Some("function_call" | "function_call_output")
            )
        }) && !self.selection.supports_tools()?
        {
            return Err(Error::Unavailable(
                "this endpoint or model cannot accept tools or tool history",
            ));
        }
        self.journal()?.check(&receipt.intent)?;
        self.check_journal(agent)?;
        self.selection.try_while_authorized(|| {
            let State { phase, window, .. } = &mut *state;
            let Phase::Paid(paid) = phase else {
                unreachable!()
            };
            let window = window.as_mut().expect("checked source");
            std::mem::swap(&mut window.items, &mut paid.items);
            window.compacted = true;
            *phase = Phase::Ready;
            Ok(())
        })
    }
}

async fn read(response: reqwest::Response) -> Result<Value> {
    if !response.status().is_success() {
        return Err(Error::http(response.status().as_u16()));
    }
    if !response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.split(';').next())
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("application/json"))
    {
        return Err(Error::Protocol("expected JSON compact response"));
    }
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(crate::transport)?;
        if body.len().saturating_add(chunk.len()) > capture::MAX_WINDOW {
            return Err(Error::Limit("compact response exceeds 2 MiB"));
        }
        body.extend_from_slice(&chunk);
    }
    aw_agent_core::json::object(&body, capture::MAX_WINDOW, aw_agent_core::json::MAX_DEPTH)
        .map_err(|_| Error::Protocol("invalid JSON compact response"))
}
