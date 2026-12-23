//! Review an original native ToolCall on its private foreground Actor before dispatch.
use super::*;
use aw_agent_core::{
    tool::{ToolBindingAuthority, ToolBindingSnapshot},
    AgentExecutionBinding, InvocationContext, JournalFuture, ToolCall,
};
use aw_host::AuthenticatedToolGrantEvidence;
use aw_policy::{Decision, PolicyDecision, Strategy};
use aw_store::{
    PolicyAdmissionFact, PolicyAdmissionRequest, PolicyAdmissionState as Phase,
    PolicyAdmissionSubject, SessionParticipationAction, WebReceipt,
};
use aw_tools_adapter::approval::{with_responder, ShellApprovalContext, ToolApprovalResponder};
use std::{path::Path, time::SystemTime};
use tokio::sync::Notify;

const WRITE_SCOPE: &str = "web.native-write.once.v1";
const BASH_SCOPE: &str = "web.native-bash.once.v1";
const TTL: Duration = Duration::from_secs(300);

fn micros(time: SystemTime) -> Result<i64> {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_micros()).ok())
        .ok_or(Error::Unavailable("approval clock unavailable"))
}

fn authorized(app: &AppState) -> Result<()> {
    if app.0.owned_sessions_only || !auth_alive(app) {
        return Err(Error::Denied("private web owner required for approval"));
    }
    Ok(())
}

#[derive(Clone)]
pub(super) struct Responder {
    app: AppState,
    tools: ToolBindingAuthority,
    run: u64,
    request: String,
    turn_deadline: Instant,
    approved_write: Arc<Mutex<Option<ApprovedWrite>>>,
}

struct ApprovedWrite {
    turn: u64,
    call: String,
    base: Option<(u64, [u8; 32])>,
}

impl Responder {
    pub(super) fn new(app: &AppState, agent: &Agent, run: u64, request: &str) -> Option<Self> {
        if app.0.owned_sessions_only
            || app.0.session.store.is_none()
            || !["write", "bash"]
                .iter()
                .any(|name| agent.requires_native_approval(name))
        {
            return None;
        }
        Some(Self {
            app: app.clone(),
            tools: agent.tool_binding_authority(),
            run,
            request: request.into(),
            turn_deadline: Instant::now() + agent.options().request_timeout,
            approved_write: Default::default(),
        })
    }

    fn live_receipt(&self, turn: u64) -> Result<(&SessionStore, WebReceipt, u64)> {
        authorized(&self.app)?;
        let session = &self.app.0.session;
        let store = session
            .store
            .as_ref()
            .ok_or(Error::Unavailable("durable approval owner required"))?;
        let receipt = store.private_web_actor_receipt(&session.actor, &self.request)?;
        let instance = lock(&session.state).snapshot.instance.clone();
        let live = composer_input::active_owner(&self.app, &instance, &receipt, self.run, turn)?;
        Ok((store, receipt, live.bound_peer_scope().4))
    }

    fn claim(
        &self,
        turn: u64,
        owner: &AgentExecutionBinding,
        reference: ApprovalRef,
        scope: &'static str,
        authority_sha256: String,
        expiry: i64,
    ) -> Result<PolicyAdmissionFact> {
        let (store, receipt, writer_epoch) = self.live_receipt(turn)?;
        if receipt.session_id != owner.session_id() || receipt.branch_id != owner.branch_id() {
            return Err(Error::Denied("approval belongs to a different Actor"));
        }
        let actor = &self.app.0.session.actor;
        let subject = store.authorize_session_participation(
            actor,
            &receipt.session_id,
            SessionParticipationAction::Submit,
        )?;
        let policy_sha = format!("{:x}", Sha256::digest(scope));
        let claimed = store.policy_admission_claim(PolicyAdmissionRequest {
            session_id: receipt.session_id.clone(),
            branch_id: receipt.branch_id.clone(),
            writer_epoch,
            turn_id: turn,
            call_id: reference.call_id,
            canonical_target: owner.canonical_ref().into(),
            request_sha256: reference.request_sha256,
            subject: PolicyAdmissionSubject::from_participation(&subject),
            policy_revision_sha256: policy_sha.clone(),
            authority_sha256,
            candidate_local: true,
            candidate_delegate_agent: false,
            guardian_required: false,
            guardian_identity: None,
            guardian_site: None,
            approval_scope: Some(scope.into()),
            authorized_approvers: vec![actor.as_str().into()],
            approval_expires_at: Some(expiry),
        })?;
        // Exactly one claimant can move this original ToolCall into AskPending.
        // A historical decision cannot install another waiter or repeat an effect.
        store.policy_admission_record_decision(
            &receipt.session_id,
            &claimed.id,
            PolicyDecision {
                decision: Decision::Ask,
                route: Some(Strategy::Local),
                revision: 1,
                approval_scope: Some(scope),
                narrow_ref: None,
            },
            &policy_sha,
        )
    }
}

pub(super) async fn drive<F: Future>(responder: Option<Responder>, work: F) -> F::Output {
    match responder {
        Some(r) => with_responder(Arc::new(r), work).await,
        None => work.await,
    }
}

pub(super) struct Waiting {
    reference: ApprovalRef,
    root: String,
    arguments: serde_json::Value,
    base: Option<(u64, [u8; 32])>,
    shell: Option<ShellApprovalContext>,
    tools: ToolBindingAuthority,
    evidence: AuthenticatedToolGrantEvidence,
    browser: Option<Authority>,
    wake: Notify,
}

pub(super) fn close_browser_wait(session: &Session) {
    if let Some(ForegroundRun::Web {
        approval: Some(wait),
        ..
    }) = &lock(&session.state).running
    {
        if wait.browser.is_some() {
            wait.wake.notify_one();
        }
    }
}

fn publish(session: &Session, state: &mut SessionState) {
    let event = wire(
        &mut state.snapshot,
        "changed",
        serde_json::json!({"approval_changed": true}),
    );
    let _ = session.events.send(event);
}

struct Registered<'a> {
    session: &'a Session,
    wait: Arc<Waiting>,
}

impl<'a> Registered<'a> {
    fn install(session: &'a Session, run: u64, wait: Waiting) -> Result<Self> {
        let wait = Arc::new(wait);
        let mut state = lock(&session.state);
        let Some(ForegroundRun::Web {
            receipt,
            owner: Some(_),
            approval,
            cancel,
            ..
        }) = &mut state.running
        else {
            return Err(Error::Conflict("approval owner changed"));
        };
        if *receipt != run || cancel.is_cancelled() || approval.is_some() {
            return Err(Error::Conflict(
                "approval no longer owns this foreground Turn",
            ));
        }
        *approval = Some(wait.clone());
        if let Some(pending) = &mut state.snapshot.pending {
            pending.approval = Some(wait.reference.clone());
        }
        publish(session, &mut state);
        Ok(Self { session, wait })
    }
}

impl Drop for Registered<'_> {
    fn drop(&mut self) {
        let mut state = lock(&self.session.state);
        if let Some(ForegroundRun::Web { approval, .. }) = &mut state.running {
            if approval
                .as_ref()
                .is_some_and(|w| Arc::ptr_eq(w, &self.wait))
            {
                *approval = None;
                if let Some(pending) = &mut state.snapshot.pending {
                    pending.approval = None;
                }
                publish(self.session, &mut state);
            }
        }
    }
}

impl ToolApprovalResponder for Responder {
    fn take_write_base(&self, ctx: &aw_agent_core::ToolContext) -> Result<Option<(u64, [u8; 32])>> {
        let approved = lock(&self.approved_write)
            .take_if(|w| {
                w.turn == ctx.turn_id
                    && w.call == ctx.call_id
                    && ctx.actor == self.app.0.session.actor
            })
            .ok_or(Error::Denied("original write review unavailable"))?;
        Ok(approved.base)
    }

    fn approve_tool<'a>(
        &'a self,
        root: &'a Path,
        invocation: &'a InvocationContext,
        owner: &'a AgentExecutionBinding,
        call: &'a ToolCall,
        binding: &'a ToolBindingSnapshot,
        shell: Option<ShellApprovalContext>,
    ) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            authorized(&self.app)?;
            let session = &self.app.0.session;
            let root = root
                .to_str()
                .ok_or(Error::Denied("workspace root cannot be displayed exactly"))?;
            let (scope, domain) = match (call.name.as_str(), &binding.effect, shell) {
                ("write", aw_agent_core::tool::ToolEffect::Write, None) => {
                    (WRITE_SCOPE, "filesystem")
                }
                ("bash", aw_agent_core::tool::ToolEffect::Process, Some(_)) => {
                    (BASH_SCOPE, "process")
                }
                _ => return Err(Error::Denied("unsupported native approval target")),
            };
            if invocation.identity.actor != session.actor
                || !matches!(invocation.purpose, aw_agent_core::InvocationPurpose::Chat)
                || invocation.scope.as_ref().is_none_or(|scope| {
                    scope.session_id != owner.session_id() || scope.branch_id != owner.branch_id()
                })
                || binding.name != call.name
                || binding.source.kind_label() != "host"
            {
                return Err(Error::Denied(
                    "approval requires the original private native tool",
                ));
            }

            // Pin the independently readable file before publishing a decision
            // target. A later inspection can never rebase the same approval.
            #[cfg(feature = "surfaces")]
            let base = if shell.is_none() {
                readable_text(&self.app, root, &call.arguments)
                    .await
                    .as_deref()
                    .map(preimage)
            } else {
                None
            };
            #[cfg(not(feature = "surfaces"))]
            let base: Option<(u64, [u8; 32])> = None;
            let mut hash = Sha256::new();
            let proposal = (scope, &self.request, root, call);
            match (shell, base) {
                (None, Some(base)) => serde_json::to_writer(&mut hash, &(proposal, base)),
                (None, None) => serde_json::to_writer(&mut hash, &proposal),
                (Some(shell), _) => serde_json::to_writer(
                    &mut hash,
                    &(proposal, shell.sandboxed, shell.runtime_binding),
                ),
            }
            .map_err(|_| Error::Protocol("cannot identify the original tool proposal"))?;
            let digest = format!("{:x}", hash.finalize());
            let evidence = AuthenticatedToolGrantEvidence::capture(
                &self.tools,
                &session.actor,
                &call.name,
                &call.name,
                domain,
                &digest,
                scope,
            )?;
            if evidence.binding() != binding {
                return Err(Error::Denied("original tool binding changed"));
            }
            let now = Instant::now();
            let mut deadline = self.turn_deadline.min(now + TTL);
            let browser = matches!(self.app.1, Authority::Browser | Authority::Trusted(_));
            if browser {
                let expires = lock(&self.app.0.auth)
                    .expires_for(self.app.1)
                    .ok_or(Error::Denied("browser access expired"))?;
                deadline = deadline.min(expires);
            }
            let expiry = micros(SystemTime::now() + deadline.saturating_duration_since(now))?;
            let reference = ApprovalRef {
                call_id: call.id.clone(),
                request_sha256: digest,
            };
            let turn = invocation.turn_id;
            let claim = {
                let (worker, owner, reference, authority) = (
                    self.clone(),
                    owner.clone(),
                    reference.clone(),
                    evidence.authority_sha256(),
                );
                move || worker.claim(turn, &owner, reference, scope, authority, expiry)
            };
            let fact = tokio::task::spawn_blocking(claim)
                .await
                .map_err(|_| Error::Storage("approval claim worker failed"))??;
            let registration = Registered::install(
                session,
                self.run,
                Waiting {
                    reference,
                    root: root.into(),
                    arguments: call.arguments.clone(),
                    base,
                    shell,
                    tools: self.tools.clone(),
                    evidence,
                    browser: browser.then_some(self.app.1),
                    wake: Notify::new(),
                },
            )?;
            authorized(&self.app)?;
            tokio::select! {
                biased;
                () = self.app.0.shutdown.cancelled() => return Err(Error::Cancelled),
                () = tokio::time::sleep_until(deadline) => return Err(Error::Timeout),
                () = registration.wait.wake.notified() => {}
            }
            let worker = self.clone();
            let wait = registration.wait.clone();
            // This worker can only commit an admission. Only the original waiting
            // Agent future can receive its result and dispatch the native tool.
            tokio::task::spawn_blocking(move || {
                let (store, _, _) = worker.live_receipt(turn)?;
                wait.evidence.with_revalidated_binding(
                    &wait.tools,
                    &worker.app.0.session.actor,
                    || {
                        store.policy_admission_consume_approval_once(
                            &fact,
                            &wait.evidence.authority_sha256(),
                        )
                    },
                )
            })
            .await
            .map_err(|_| Error::Storage("approval consumption worker failed"))??;
            if shell.is_none() {
                *lock(&self.approved_write) = Some(ApprovedWrite {
                    turn,
                    call: call.id.clone(),
                    base,
                });
            }
            Ok(())
        })
    }
}

use aw_client::protocol::{ApprovalAction as Action, ApprovalCommand as Command};

fn waiting<'a>(cmd: &Command, state: &'a SessionState) -> Option<&'a Arc<Waiting>> {
    let ForegroundRun::Web {
        receipt,
        approval: Some(wait),
        cancel,
        ..
    } = state.running.as_ref()?
    else {
        return None;
    };
    let pending = state.snapshot.pending.as_ref()?;
    (!cancel.is_cancelled()
        && *receipt == pending.run_id
        && pending.steer.as_ref()?.request_id == cmd.request_id
        && wait.reference.call_id == cmd.call_id
        && wait.reference.request_sha256 == cmd.request_sha256)
        .then_some(wait)
}

#[cfg(feature = "surfaces")]
fn preimage(text: &str) -> (u64, [u8; 32]) {
    (text.len() as u64, Sha256::digest(text.as_bytes()).into())
}

#[cfg(feature = "surfaces")]
async fn readable_text(
    app: &AppState,
    root: &str,
    arguments: &serde_json::Value,
) -> Option<String> {
    let host = app.0.surfaces.as_ref()?;
    if host.root() != Path::new(root) {
        return None;
    }
    let caps = host.capabilities();
    let target = surface_read::Target {
        source_id: caps.source_id,
        scope_id: caps.view_root.id,
        owner_epoch: lock(&app.0.session.state).snapshot.instance.clone(),
        resource: surface_read::Resource::File {
            path: arguments["path"].as_str()?.to_owned(),
        },
    };
    let mut file = surface_read::read_with_host(app, host.clone(), &target)
        .await
        .ok()?;
    match file["result"]["text"].take() {
        serde_json::Value::String(text) => Some(text),
        _ => None,
    }
}

#[cfg(feature = "surfaces")]
async fn read_review_base(
    app: &AppState,
    cmd: &Command,
) -> Option<(Arc<Waiting>, serde_json::Value)> {
    if !matches!(cmd.action, Action::Inspect) || !auth_alive(app) {
        return None;
    }
    let wait = waiting(cmd, &lock(&app.0.session.state))?.clone();
    let expected = wait.base?;
    let text = readable_text(app, &wait.root, &wait.arguments).await?;
    let base = if preimage(&text) == expected {
        serde_json::json!({"status":"matched", "text":text})
    } else {
        serde_json::json!({"status":"changed"})
    };
    Some((wait, base))
}

fn perform(
    app: &AppState,
    cmd: Command,
    review: Option<(Arc<Waiting>, serde_json::Value)>,
) -> Result<serde_json::Value> {
    authorized(app)?;
    let session = &app.0.session;
    let store = session
        .store
        .as_ref()
        .ok_or(Error::Unavailable("durable approval owner required"))?;
    let receipt = store.private_web_actor_receipt(&session.actor, &cmd.request_id)?;
    let turn = receipt
        .turn_id
        .ok_or(Error::Conflict("original Turn unavailable"))?;
    let (instance, wait) = {
        let state = lock(&session.state);
        (
            state.snapshot.instance.clone(),
            waiting(&cmd, &state).cloned(),
        )
    };
    let open = wait.as_ref().is_some_and(|w| {
        w.browser
            .is_none_or(|authority| auth_alive(&AppState(app.0.clone(), authority)))
    }) && composer_input::active_owner(app, &instance, &receipt, receipt.run_id, turn)
        .is_ok();
    let mut fact = store
        .policy_admission_replay(
            &session.actor,
            &receipt.session_id,
            &receipt.branch_id,
            turn,
            &cmd.call_id,
            &cmd.request_sha256,
        )?
        .ok_or(Error::Denied("original tool approval unavailable"))?;
    let tool = match fact.request.approval_scope.as_deref() {
        Some(WRITE_SCOPE) => "write",
        Some(BASH_SCOPE) => "bash",
        _ => return Err(Error::Denied("original tool approval unavailable")),
    };
    let decision = match cmd.action {
        Action::Inspect
            if cmd.expected_instance.is_some() || cmd.run_id.is_some() || cmd.turn_id.is_some() =>
        {
            return Err(Error::Protocol(
                "inspection does not take a live approval target",
            ));
        }
        Action::Inspect => None,
        Action::Approve => Some(true),
        Action::Decline => Some(false),
    };
    if let Some(approve) = decision {
        if cmd.expected_instance.as_deref() != Some(instance.as_str())
            || cmd.run_id != Some(receipt.run_id)
            || cmd.turn_id != Some(turn)
        {
            return Err(Error::Conflict("original tool approval target changed"));
        }
        match fact.state {
            Phase::AskApproved | Phase::Consumed if approve => {}
            Phase::AskDenied if !approve => {}
            Phase::AskPending if open => {
                fact = store.policy_admission_decide_live(
                    &session.actor,
                    &receipt.session_id,
                    &fact.id,
                    approve,
                )?;
                if let Some(wait) = &wait {
                    wait.wake.notify_one();
                }
            }
            _ => {
                return Err(Error::Conflict(
                    "tool approval is closed or already decided differently",
                ))
            }
        }
    }
    let now = micros(SystemTime::now())?;
    let status = match fact.state {
        Phase::AskPending if fact.request.approval_expires_at.is_some_and(|t| t <= now) => {
            "expired"
        }
        Phase::AskPending if open => "pending",
        Phase::AskApproved => "approved",
        Phase::AskDenied => "declined",
        Phase::Consumed => "consumed",
        Phase::AskExpired => "expired",
        _ => "closed",
    };
    let mut reply = serde_json::json!({
        "status":status, "tool":tool, "call_id":cmd.call_id, "request_sha256":cmd.request_sha256,
        "expires_at":fact.request.approval_expires_at,
    });
    if let Some(wait) = wait.filter(|_| status == "pending") {
        wait.evidence.revalidate(&wait.tools)?;
        reply["root"] = wait.root.as_str().into();
        if let Some(shell) = wait.shell {
            reply["sandboxed"] = shell.sandboxed.into();
            reply["arguments"] = wait.arguments.clone();
        } else {
            reply["expected_sha256"] = serde_json::Value::Null;
            if let Some((_, base)) = review.filter(|(original, _)| Arc::ptr_eq(&wait, original)) {
                if let Some(text) = base["text"].as_str() {
                    reply["expected_sha256"] =
                        format!("{:x}", Sha256::digest(text.as_bytes())).into();
                }
                reply["review_base"] = base;
            }
            reply["path"] = wait.arguments["path"].clone();
            reply["content"] = wait.arguments["content"].clone();
            reply["create_only"] = false.into();
        }
    }
    Ok(reply)
}

pub(super) async fn handle(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<Json<Command>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Json<serde_json::Value>> {
    let Json(cmd) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid approval action"))?;
    execute_command(&app, cmd).await.map(Json)
}

pub(super) async fn execute_command(app: &AppState, cmd: Command) -> ApiResult<serde_json::Value> {
    validate_prompt_id(&cmd.request_id)?;
    if cmd.call_id.is_empty()
        || cmd.call_id.len() > aw_agent_kernel::turn::MAX_CALL_ID_BYTES
        || !cmd
            .call_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
        || cmd.request_sha256.len() != 64
        || !cmd.request_sha256.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid original approval reference",
        ));
    }
    #[cfg(feature = "surfaces")]
    let review = read_review_base(app, &cmd).await;
    #[cfg(not(feature = "surfaces"))]
    let review = None;
    let worker = app.clone();
    // Reauthorize the original Store receipt and the live wait after any Files read.
    let reply = store_work(move || perform(&worker, cmd, review)).await?;
    if !auth_alive(app) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "browser access expired"));
    }
    Ok(reply)
}
