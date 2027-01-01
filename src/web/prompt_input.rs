//! Admit an ordinary browser prompt on its bound Actor when that Actor can carry it.
use super::*;
use crate::actor_owner::Service;
use aw_agent_core::{
    input_history::{Origin, Source},
    ProviderSelection, TurnOptions,
};
use aw_store::{WebInputRequest, WebReceipt};

pub(super) const BODY_LIMIT: usize = {
    let limit = API_BODY_LIMIT;
    #[cfg(feature = "prompt-media")]
    let limit =
        limit + TurnOptions::MAX_MEDIA_BYTES.div_ceil(3) * 4 + TurnOptions::MAX_INPUT_PARTS * 4;
    #[cfg(feature = "structured-output")]
    let limit = limit + aw_agent_core::OutputSchema::MAX_BYTES;
    limit
};

#[cfg(feature = "structured-output")]
pub(super) fn present_schema<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> std::result::Result<Option<Box<serde_json::value::RawValue>>, D::Error> {
    // A supplied null must fail schema validation, while omission selects plain text.
    Box::<serde_json::value::RawValue>::deserialize(de).map(Some)
}

pub(super) fn private_browser(app: &AppState) -> bool {
    !app.0.owned_sessions_only
        && matches!(
            app.1,
            Authority::Browser | Authority::LocalWeb | Authority::Trusted(_)
        )
}

/// Only fresh gestures on the single-owner browser routes. Team drafts and
/// Unix clients reuse these handlers without proving who wrote the text.
pub(super) fn composer_source(app: &AppState) -> Source {
    if private_browser(app) {
        Source::new(Origin::Human)
    } else {
        Source::default()
    }
}

/// Shared base identity for browser and same-user native prompt admission/lookup.
pub(super) fn fingerprint(
    command: &PromptCommand,
    account: &str,
    model: &str,
    actor: &str,
) -> ApiResult<[u8; 32]> {
    let bytes = serde_json::to_vec(&(
        command.expected_revision,
        &command.prompt,
        account,
        model,
        actor,
        &command.session_id,
        &command.branch_id,
        &command.retry_operation_id,
    ))
    .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid prompt"))?;
    Ok(hash(&bytes))
}

pub(super) async fn prepare(
    command: PromptCommand,
    fingerprint: [u8; 32],
) -> ApiResult<(PromptCommand, TurnOptions, [u8; 32])> {
    #[cfg(any(feature = "structured-output", feature = "prompt-media"))]
    {
        #[cfg(feature = "structured-output")]
        let has_schema = command.output_schema.is_some();
        #[cfg(not(feature = "structured-output"))]
        let has_schema = false;
        #[cfg(feature = "prompt-media")]
        let has_media = !command.attachments.is_empty();
        #[cfg(not(feature = "prompt-media"))]
        let has_media = false;

        if has_schema || has_media {
            return tokio::task::spawn_blocking(move || {
                let mut command = command;
                let mut options = TurnOptions::default();
                let mut fingerprint = fingerprint;
                #[cfg(feature = "prompt-media")]
                if has_media {
                    fingerprint =
                        prompt_attachments::prepare(&mut command, &mut options, fingerprint)?;
                }
                #[cfg(feature = "structured-output")]
                if let Some(raw) = command.output_schema.take() {
                    let schema = aw_agent_core::OutputSchema::from_slice(raw.get().as_bytes())
                        .map_err(|e| match e {
                            Error::Limit(reason) => ApiError(StatusCode::PAYLOAD_TOO_LARGE, reason),
                            _ => ApiError(
                                StatusCode::UNPROCESSABLE_ENTITY,
                                "invalid or unsupported final answer schema",
                            ),
                        })?;
                    let mut hash = Sha256::new();
                    hash.update(b"aw.web.prompt.output-schema.v1\0");
                    hash.update(fingerprint);
                    serde_json::to_writer(&mut hash, schema.schema())
                        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid schema"))?;
                    fingerprint = hash.finalize().into();
                    options.output_schema = Some(schema);
                }
                Ok((command, options, fingerprint))
            })
            .await
            .map_err(|_| {
                ApiError(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "prompt option validation failed",
                )
            })?;
        }
    }
    Ok((command, TurnOptions::default(), fingerprint))
}

#[derive(Clone)]
pub(super) struct WebInput {
    pub owner: Arc<Service>,
    input_id: String,
}

impl WebInput {
    pub fn withdraw_unstarted(&self) -> Result<()> {
        self.owner.withdraw_unstarted_input(&self.input_id)?;
        Ok(())
    }
}

// A committed Turn can outlive its worker or its Input claim. Project only
// the exact receipt; reading it neither settles the claim nor permits replay.
pub(super) fn failed_result(
    input: Option<&WebInput>,
    p: &PersistentSession,
    request: &str,
    digest: &str,
    run_id: u64,
    lost: bool,
) -> Result<Option<Turn>> {
    if !lost && input.is_none_or(|i| i.withdraw_unstarted().is_ok()) {
        return Ok(None);
    }
    let turn = p
        .store
        .web_result(&p.actor, request, digest)?
        .filter(|(r, _)| {
            r.run_id == run_id
                && (r.state == "settled" || (lost && r.state == "interrupted"))
                && r.input_id.as_deref() == input.map(|i| i.input_id.as_str())
        })
        .and_then(|(_, turn)| turn)
        .filter(|turn| {
            lost || (turn.outcome != aw_agent_core::Outcome::Completed && turn.needs_reconciliation)
        })
        .ok_or(Error::Storage("web Input settlement requires inspection"))?;
    Ok(Some(turn))
}

pub(super) enum Reservation {
    New(WebReceipt, Option<WebInput>),
    Observed(WebReceipt),
    OptionsUnavailable,
}

pub(super) fn lookup(
    store: &SessionStore,
    actor: &PrincipalId,
    request_id: &str,
    fingerprint: &str,
    agent: Option<&aw_control::AgentRef>,
) -> Result<Option<WebReceipt>> {
    match agent {
        Some(reference) => {
            store.lookup_web_for_agent(actor, request_id, fingerprint, reference.as_str())
        }
        None => store.lookup_web(actor, request_id, fingerprint),
    }
}

pub(super) fn reserve(
    host: &AppInner,
    agent: &Agent,
    p: &PersistentSession,
    selection: &ProviderSelection,
    (command, source): (&PromptCommand, Source),
    options: &aw_agent_core::TurnOptions,
    web: WebInputRequest<'_>,
) -> Result<Reservation> {
    let session = p.handle.session_id();
    let branch = p.handle.branch()?.id;
    if command.session_id.as_deref().is_some_and(|s| s != session)
        || command.branch_id.as_deref().is_some_and(|b| b != branch)
    {
        return Err(Error::Conflict("original web target changed"));
    }
    if command.canonical_agent.as_ref().is_some_and(|expected| {
        p.allow_transfer
            || agent
                .execution_binding()
                .is_none_or(|binding| binding.canonical_ref() != expected.as_str())
    }) {
        return Err(Error::Conflict("original foreground Agent changed"));
    }
    // Preserve the existing direct prompt for inputs outside the Actor envelope
    // and retries whose original operation still owns the admission.
    let eligible = command.retry_operation_id.is_none()
        && command.prompt.len() <= aw_agent_kernel::message::MAX_PAYLOAD_BYTES
        && !command.prompt.contains('\0')
        && agent
            .default_selection()
            .is_ok_and(|bound| bound.same_selection(selection));
    if eligible {
        if let Some(owner) = bound_owner(host, agent, p, &branch)? {
            let submit = || {
                if command.resume_revision.is_some() {
                    return owner.resume_web_text(agent, selection, &command.prompt, &web);
                }
                #[cfg(any(feature = "prompt-media", feature = "structured-output"))]
                if !options.is_empty() {
                    return owner.submit_web_options(
                        agent,
                        selection,
                        &command.prompt,
                        &web,
                        options,
                        source,
                    );
                }
                owner.submit_web_text(agent, selection, &command.prompt, &web, source)
            };
            let receipt = match submit() {
                Ok(receipt) => receipt,
                Err(error) => {
                    if command.resume_revision.is_some() {
                        return Err(error);
                    }
                    return match lookup(
                        &p.store,
                        &p.actor,
                        &command.request_id,
                        web.fingerprint,
                        command.canonical_agent.as_ref(),
                    )? {
                        Some(receipt) => Ok(Reservation::Observed(receipt)),
                        None => Err(error),
                    };
                }
            };
            let input_id = receipt
                .input_id
                .clone()
                .ok_or(Error::Storage("web admission lost its Actor Input"))?;
            return Ok(Reservation::New(
                receipt,
                Some(WebInput {
                    owner: Arc::new(owner),
                    input_id,
                }),
            ));
        }
    }
    if command.resume_revision.is_some() {
        return Err(Error::Denied(
            "resume requires the original ordinary Actor owner",
        ));
    }
    if command.canonical_agent.is_some() {
        return Err(Error::Denied(
            "canonical submission requires the original bound Actor",
        ));
    }
    if !options.is_empty() {
        return Ok(Reservation::OptionsUnavailable);
    }
    let (receipt, new) = p.store.reserve_web_prompt(
        &p.actor,
        &web,
        session,
        &branch,
        command.retry_operation_id.as_deref(),
    )?;
    Ok(if new {
        Reservation::New(receipt, None)
    } else {
        Reservation::Observed(receipt)
    })
}

/// Resolve the retained attached controller, or the single-user host's lazy original Agent.
pub(super) fn bound_owner(
    host: &AppInner,
    agent: &Agent,
    p: &PersistentSession,
    branch: &str,
) -> Result<Option<Service>> {
    let session = p.handle.session_id();
    let info = p.store.session(&p.actor, session)?;
    if info.imported
        || info.owner != p.actor
        || agent
            .execution_binding()
            .is_none_or(|binding| binding.session_id() != session || binding.branch_id() != branch)
    {
        return Ok(None);
    }
    let mut owner = lock(&host.session.web_actor);
    if owner.as_ref().is_some_and(|owner| {
        let (_, original, original_branch, _, _) = owner.bound_peer_scope();
        original != session || original_branch != branch
    }) {
        *owner = None;
    }
    if owner.is_none()
        && cfg!(target_os = "linux")
        && host.local_settings.is_some()
        && !host.owned_sessions_only
        && p.store.directory().is_some()
        && agent.requested_tool_envelope_grants()?.len() <= aw_agent_kernel::envelope::MAX_GRANTS
    {
        *owner = Some(Service::attach_for_agent(
            p.store.clone(),
            session,
            branch,
            agent,
        )?);
    }
    let retained = owner.clone();
    drop(owner);
    retained
        .map(|owner| for_driver(owner, agent, p))
        .transpose()
}

// A reload can replace the journal cursor without changing the Actor binding.
// Bind the driver clone to the very handle installed by this projection.
pub(super) fn for_driver(owner: Service, agent: &Agent, p: &PersistentSession) -> Result<Service> {
    if agent.session_executor().is_some() {
        owner.with_worker_journal(Arc::new(p.handle.clone()))
    } else {
        Ok(owner)
    }
}
