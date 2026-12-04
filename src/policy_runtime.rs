//! One replay-stable admission guardian over the existing tool-free auxiliary executor.
//!
//! This module never grants an operation. The caller must first resolve exact
//! positive authority with aw-policy and still revalidate ToolPolicy/Envelope/
//! resource/payer authority when consuming the durable decision.

use aw_agent_core::{
    tool::ToolBindingAuthority, AuxiliaryInput, Error, Outcome, PrincipalId, ProviderSelection,
    Result,
};
use aw_host::AuthenticatedToolGrantEvidence;
use aw_policy::{AuthorizedPolicy, Decision, PolicyDecision, Strategy};
use aw_store::{
    PolicyAdmissionFact, PolicyAdmissionRequest, PolicyAdmissionState, PolicyGuardianJournal,
    RemoteStartPolicyAdmission, SessionStore,
};
#[cfg(test)]
use aw_store::{PolicyAdmissionSubject, SessionParticipationAction};
use aw_tools::remote_start::{
    RemoteSessionAction, RemoteStartAuthorization, RemoteStartIntent, RemoteStartIssuer,
    RemoteStartSource,
};
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use std::future::Future;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WireDecision {
    Allow,
    Deny,
    Ask,
    Narrow,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WireRoute {
    Local,
    DelegateAgent,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GuardianDecisionWire {
    decision: WireDecision,
    #[serde(default)]
    route: Option<WireRoute>,
    #[serde(default)]
    approval_scope: Option<String>,
    #[serde(default)]
    narrow_ref: Option<String>,
}

fn terminal_or_waiting(state: PolicyAdmissionState) -> bool {
    matches!(
        state,
        PolicyAdmissionState::Allowed
            | PolicyAdmissionState::Denied
            | PolicyAdmissionState::AskPending
            | PolicyAdmissionState::AskApproved
            | PolicyAdmissionState::AskDenied
            | PolicyAdmissionState::AskExpired
            | PolicyAdmissionState::Narrowed
            | PolicyAdmissionState::Consumed
    )
}

fn check_guardian_identity(
    request: &PolicyAdmissionRequest,
    selected: &ProviderSelection,
) -> Result<()> {
    if request.guardian_identity.as_ref() != Some(selected.identity())
        || request.guardian_site.as_deref() != Some(selected.identity().inference_executor.as_str())
    {
        return Err(Error::Denied(
            "guardian provider/payer/site differs from the captured admission",
        ));
    }
    Ok(())
}

fn route(value: Option<WireRoute>) -> Option<Strategy> {
    value.map(|route| match route {
        WireRoute::Local => Strategy::Local,
        WireRoute::DelegateAgent => Strategy::DelegateAgent,
    })
}

fn decision(value: WireDecision) -> Decision {
    match value {
        WireDecision::Allow => Decision::Allow,
        WireDecision::Deny => Decision::Deny,
        WireDecision::Ask => Decision::Ask,
        WireDecision::Narrow => Decision::Narrow,
    }
}

fn decode_sha256(value: &str) -> Result<[u8; 32]> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(Error::Denied("invalid remote Start authority digest"));
    }
    let mut out = [0u8; 32];
    for (index, pair) in value.as_bytes().chunks_exact(2).enumerate() {
        let high = (pair[0] as char)
            .to_digit(16)
            .ok_or(Error::Denied("invalid remote Start authority digest"))?;
        let low = (pair[1] as char)
            .to_digit(16)
            .ok_or(Error::Denied("invalid remote Start authority digest"))?;
        out[index] = ((high << 4) | low) as u8;
    }
    Ok(out)
}

/// Inputs for one source-fenced Remote Start admission. Grouping the authority
/// tuple makes it explicit which facts are consumed at the same linearization
/// boundary and keeps future evidence additions from widening a positional API.
pub struct RemoteStartAdmissionRequest<'a> {
    pub store: &'a SessionStore,
    pub authority: &'a ToolBindingAuthority,
    pub actor: &'a PrincipalId,
    pub evidence: &'a AuthenticatedToolGrantEvidence,
    pub session: &'a str,
    pub policy_admission_id: &'a str,
    pub current_policy_revision_sha256: &'a str,
    pub current_authority_sha256: &'a str,
    pub selected_route: Strategy,
    pub authorized_narrow_ref: Option<&'a str>,
    pub intent: RemoteStartIntent,
    pub issuer: RemoteStartIssuer,
}

/// Immutable semantic identity needed to recover a Start that was already
/// committed. Deliberately excludes the target lease and issuer: replay reuses
/// those original facts instead of consulting current issuer trust.
pub struct RemoteStartReplayRequest<'a> {
    pub store: &'a SessionStore,
    pub actor: &'a PrincipalId,
    pub session: &'a str,
    pub policy_admission_id: &'a str,
    pub original_invocation_id: &'a str,
    pub effect_attempt_id: &'a str,
    pub turn_id: u64,
    pub call_id: &'a str,
    pub operation: &'a str,
    pub canonical_ref: &'a str,
    pub arguments_sha256: [u8; 32],
    pub original_request_sha256: [u8; 32],
    pub session_action: RemoteSessionAction,
}

/// Recover an exact committed Start without obtaining a current issuer or
/// target lease. A reused attempt identity with different semantic input fails
/// closed; only the original persisted target/issuer evidence is returned.
pub fn recover_remote_start(
    request: RemoteStartReplayRequest<'_>,
) -> Result<Option<RemoteStartAuthorization>> {
    let Some(existing) = request.store.remote_start_lookup_attempt(
        request.actor,
        request.session,
        request.original_invocation_id,
        request.effect_attempt_id,
    )?
    else {
        return Ok(None);
    };
    existing
        .validate()
        .map_err(|_| Error::Denied("invalid persisted remote Start authorization"))?;
    let intent = &existing.intent;
    if intent.original_invocation_id != request.original_invocation_id
        || intent.effect_attempt_id != request.effect_attempt_id
        || intent.turn_id != request.turn_id
        || intent.call_id != request.call_id
        || intent.operation != request.operation
        || intent.canonical_ref != request.canonical_ref
        || intent.arguments_sha256 != request.arguments_sha256
        || intent.original_request_sha256 != request.original_request_sha256
        || intent.session_action != request.session_action
        || existing.provenance.actor != request.actor.as_str()
        || existing.provenance.session_id != request.session
        || existing.provenance.policy_admission_id != request.policy_admission_id
    {
        return Err(Error::Conflict(
            "remote Start replay identity was reused with changed semantic input",
        ));
    }
    Ok(Some(existing))
}

/// Commit one source-fenced remote Start under the exact current ToolBinding.
/// Exact replay lookup happens first so a committed attempt remains the same
/// attempt after later revocation; changed intent can never mint a replacement.
pub fn authorize_remote_start(
    request: RemoteStartAdmissionRequest<'_>,
) -> Result<RemoteStartAuthorization> {
    let RemoteStartAdmissionRequest {
        store,
        authority,
        actor,
        evidence,
        session,
        policy_admission_id,
        current_policy_revision_sha256,
        current_authority_sha256,
        selected_route,
        authorized_narrow_ref,
        intent,
        issuer,
    } = request;
    if let Some(existing) = store.remote_start_lookup(actor, session, &intent)? {
        return Ok(existing);
    }

    let operation = evidence.operation_context();
    if operation.operation != intent.operation
        || operation.resource_scope != intent.canonical_ref
        || evidence.binding().source.epoch != operation.source_epoch
        || evidence.binding().execution_site != operation.site
    {
        return Err(Error::Denied(
            "remote Start differs from the exact authenticated ToolBinding",
        ));
    }
    let source_kind = operation.source_kind.as_str();
    let source = RemoteStartSource {
        source_kind: source_kind.into(),
        source_id: operation.source_id.to_owned(),
        source_epoch: operation.source_epoch,
        site: operation.site.to_owned(),
        resource_scope: operation.resource_scope.to_owned(),
        grant_sha256: decode_sha256(&evidence.authority_sha256())?,
    };

    evidence.with_revalidated_binding(authority, actor, || {
        store.remote_start_authorize(
            actor,
            session,
            RemoteStartPolicyAdmission {
                id: policy_admission_id,
                current_policy_revision_sha256,
                current_authority_sha256,
                selected_route: Some(selected_route),
                authorized_narrow_ref,
            },
            intent,
            source,
            issuer,
        )
    })
}

/// Inputs for one already-authorized guardian attempt. Grouped as one value so
/// the call site makes the authority tuple explicit without a wide positional
/// parameter list.
pub struct AdmissionGuardianRequest<'a> {
    pub store: &'a SessionStore,
    pub actor: &'a PrincipalId,
    pub request: PolicyAdmissionRequest,
    pub authorized: AuthorizedPolicy,
    pub selected: &'a ProviderSelection,
    pub input: &'a AuxiliaryInput,
    pub decision_revision: u64,
}

/// Execute at most one guardian inference for one already-authorized operation.
/// The original policy claim and all approval/provider/payer evidence must be
/// prepared before this function is called.
pub async fn run_admission_guardian<C>(
    admission: AdmissionGuardianRequest<'_>,
    cancel: C,
) -> Result<PolicyAdmissionFact>
where
    C: Future<Output = ()> + Send,
{
    run_admission_guardian_with_steps(admission, None, cancel).await
}

/// Trusted native opt-in to just the candidate's ordered auxiliary Step Hooks.
/// Manage on the claim's Agent and current private candidate access are required.
/// Only stateless, dependency-free Hooks receive Side Step evidence. No parent
/// binding, context, Tools, Route or fixed Hooks enter this execution.
/// A lost response still recovers the original claim before inspecting preparation.
pub async fn run_admission_guardian_with_steps<C>(
    admission: AdmissionGuardianRequest<'_>,
    steps: Option<(
        &aw_control::HarnessSummary,
        &aw_host::NativeHarnessPreparation,
    )>,
    cancel: C,
) -> Result<PolicyAdmissionFact>
where
    C: Future<Output = ()> + Send,
{
    run_admission_guardian_with_hooks(
        admission,
        steps.map(|(candidate, prepared)| {
            (
                aw_store::GuardianSelection {
                    candidate,
                    stages: aw_agent_core::AuxiliaryHookStages::Steps,
                    state: None,
                },
                prepared,
            )
        }),
        cancel,
    )
    .await
}

/// Independent native policy selection; Prompt disclosure is a distinct claim
/// over one host-supplied operation message, never the parent Agent's context.
/// A directly dependent Hook may receive its owner's exact release during Prompt only.
pub async fn run_admission_guardian_with_hooks(
    admission: AdmissionGuardianRequest<'_>,
    hooks: Option<(
        aw_store::GuardianSelection<'_>,
        &aw_host::NativeHarnessPreparation,
    )>,
    cancel: impl Future<Output = ()> + Send,
) -> Result<PolicyAdmissionFact> {
    let AdmissionGuardianRequest {
        store,
        actor,
        request,
        authorized,
        selected,
        input,
        decision_revision,
    } = admission;
    if decision_revision == 0 {
        return Err(Error::Denied("policy decision revision is invalid"));
    }
    if !request.guardian_required {
        return Err(Error::Denied(
            "admission guardian requires a pre-reserved guardian attempt",
        ));
    }
    aw_store::PreparedPolicyGuardian::check_output_budget(input.max_output_bytes)?;

    // Replay lookup precedes mutable policy/provider authority. Recovering an
    // already committed decision is factual observation, not a new paid/effect
    // attempt. Current authority is required only below when work may start.
    if request.subject.actor != *actor {
        return Err(Error::Denied(
            "guardian caller differs from original subject",
        ));
    }
    let mut claim_selection = hooks.map(|(selection, _)| selection);
    let bound_state;
    if let Some((selection, prepared)) =
        hooks.filter(|(s, _)| s.stages == aw_agent_core::AuxiliaryHookStages::PromptAndSteps)
    {
        // Only a fresh claim needs preflight: the wrong release would otherwise
        // pin an unusable selection. The lookup is not the claim's replay match.
        if store
            .policy_admission_replay(
                actor,
                &request.session_id,
                &request.branch_id,
                request.turn_id,
                &request.call_id,
                &request.request_sha256,
            )?
            .is_none()
        {
            check_guardian_identity(&request, selected)?;
            bound_state = prepared.check_guardian_binding(selection, selected)?;
            claim_selection = Some(aw_store::GuardianSelection {
                state: bound_state.as_ref(),
                ..selection
            });
        }
    }
    let claimed = store.policy_admission_claim_with_hooks(request, claim_selection)?;
    if terminal_or_waiting(claimed.state) {
        return Ok(claimed);
    }
    match claimed.state {
        PolicyAdmissionState::Claimed => {}
        PolicyAdmissionState::GuardianStarted
        | PolicyAdmissionState::GuardianUnknown
        | PolicyAdmissionState::GuardianSettled => {
            return Err(Error::Conflict(
                "guardian attempt already started/settled ambiguously; inspect, do not replay",
            ))
        }
        _ => unreachable!("terminal states handled above"),
    }

    let effective = authorized.effective();
    if claimed.request.candidate_local != effective.routes().contains(Strategy::Local)
        || claimed.request.candidate_delegate_agent
            != effective.routes().contains(Strategy::DelegateAgent)
    {
        return Err(Error::Denied(
            "policy admission candidate routes differ from resolved authority",
        ));
    }
    selected.revalidate()?;
    check_guardian_identity(&claimed.request, selected)?;

    let journal = PolicyGuardianJournal::new(
        store.clone(),
        actor.clone(),
        claimed.request.session_id.clone(),
        claimed.id.clone(),
    );
    let guardian = match hooks {
        Some((selection, prepared)) => {
            prepared.prepare_guardian_hooks(journal, &claimed, selection)?
        }
        None => journal.fixed(),
    };
    let result = guardian.execute(selected, input, cancel).await?;
    if result.outcome != Outcome::Completed {
        return Err(Error::Conflict(
            "policy guardian did not yield a complete decision; inspect, do not replay",
        ));
    }

    let parsed: GuardianDecisionWire = serde_json::from_str(result.text.trim())
        .map_err(|_| Error::Protocol("policy guardian returned invalid decision JSON"))?;
    let route = route(parsed.route);
    let policy_decision = PolicyDecision {
        decision: decision(parsed.decision),
        revision: decision_revision,
        route,
        approval_scope: parsed.approval_scope.as_deref(),
        narrow_ref: parsed.narrow_ref.as_deref(),
    };
    policy_decision
        .validate(effective)
        .map_err(|_| Error::Denied("guardian decision exceeds the resolved policy envelope"))?;

    let digest = format!("{:x}", Sha256::digest(result.text.as_bytes()));
    selected.revalidate()?;
    guardian.record_decision(policy_decision, &digest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    struct Temp(std::path::PathBuf);

    #[cfg(unix)]
    impl Temp {
        fn new() -> Self {
            use std::os::unix::fs::DirBuilderExt;
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "aw-policy-runtime-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::SeqCst)
            ));
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&path)
                .unwrap();
            Self(path)
        }
    }

    #[cfg(unix)]
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(unix)]
    fn policy_subject(
        store: &SessionStore,
        actor: &PrincipalId,
        session: &str,
    ) -> PolicyAdmissionSubject {
        PolicyAdmissionSubject::from_participation(
            &store
                .authorize_session_participation(actor, session, SessionParticipationAction::Submit)
                .unwrap(),
        )
    }

    #[cfg(unix)]
    type GuardianReply = Box<dyn FnOnce(&[aw_agent_core::Message]) -> &'static str + Send>;

    #[cfg(unix)]
    struct GuardianProvider {
        calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        on_reply: std::sync::Mutex<Option<GuardianReply>>,
    }

    #[cfg(unix)]
    impl aw_agent_core::Provider for GuardianProvider {
        fn stream<'a>(
            &'a self,
            messages: &'a [aw_agent_core::Message],
            _model: &'a str,
            sink: &'a mut aw_agent_core::DeltaSink<'_>,
        ) -> aw_agent_core::CompletionFuture<'a> {
            Box::pin(async move {
                self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let reply = self.on_reply.lock().unwrap().take();
                sink(
                    reply.map_or(r#"{"decision":"allow","route":"local"}"#, |respond| {
                        respond(messages)
                    }),
                )?;
                Ok(aw_agent_core::CompletionMeta {
                    finish_reason: "stop".into(),
                    usage: aw_agent_core::Usage {
                        input_tokens: Some(11),
                        output_tokens: Some(7),
                    },
                })
            })
        }
    }

    #[cfg(unix)]
    struct RemoteBashTool;

    #[cfg(unix)]
    impl aw_agent_core::Tool for RemoteBashTool {
        fn spec(&self) -> aw_agent_core::ToolSpec {
            aw_agent_core::ToolSpec {
                name: "bash".into(),
                description: "remote Start fixture".into(),
                parameters: serde_json::json!({"type":"object"}),
                effect: aw_agent_core::ToolEffect::Process,
            }
        }

        fn validate(&self, _arguments: &serde_json::Value) -> Result<()> {
            Ok(())
        }

        fn execute<'a>(
            &'a self,
            _ctx: aw_agent_core::ToolContext,
            _arguments: &'a serde_json::Value,
        ) -> aw_agent_core::ToolFuture<'a> {
            Box::pin(async { Ok(aw_agent_core::ToolOutput::text("unused")) })
        }
    }

    #[cfg(unix)]
    fn session_binding() -> aw_store::SessionBinding {
        aw_store::SessionBinding {
            working_directory: std::path::PathBuf::from("/tmp"),
            tool_root: std::path::PathBuf::from("/tmp"),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn completed_guardian_replay_survives_policy_change_without_reauthorizing_effect() {
        use aw_agent_core::{Agent, AgentOptions, TurnJournal, TurnStart};
        use aw_policy::{
            AuthenticatedGrantPath, Effect, GrantRestrictions, GrantSubject, OperationContext,
            PolicyContext, SourceKind,
        };
        use std::{
            future::pending,
            sync::{
                atomic::{AtomicUsize, Ordering},
                Arc,
            },
            time::Duration,
        };

        let temp = Temp::new();
        let calls = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(GuardianProvider {
            calls: calls.clone(),
            on_reply: Default::default(),
        });
        let mut agent = Agent::builder(provider.clone(), AgentOptions::new("fixture", "model"))
            .build()
            .unwrap();
        let actor = agent.actor().clone();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch) = store
            .create(&actor, "policy guardian", session_binding())
            .unwrap();
        let (view, handle) = store.activate(&actor, &session.id, &branch.id).unwrap();
        agent
            .load_history(view.history, Some(Arc::new(handle.clone())))
            .unwrap();
        let identity = agent.default_identity().unwrap();
        handle
            .begin(TurnStart {
                turn_id: 1,
                prompt: "gated operation".into(),
                identity: identity.clone(),
            })
            .await
            .unwrap();
        let writer_epoch = store
            .workspace_writer(&actor, None, &session.workspace_id)
            .unwrap()
            .writer_epoch;
        let selected = agent
            .provider_accounts()
            .select(&actor, &identity.account_id, &identity.model)
            .unwrap();

        let operation = OperationContext {
            operation: "tools.fs.read",
            source_kind: SourceKind::Host,
            source_id: "trusted-host",
            source_epoch: 1,
            effect: Effect::Read,
            site: "local",
            target_domain: "d:local",
            resource_scope: "/d:local/i:owner/p:repo",
        };
        let context = PolicyContext {
            actor: actor.as_str(),
            domain: "d:local",
            active_team: None,
            workspace: "/d:local/i:owner/p:repo",
            session: Some("/d:local/i:local/p:repo/a:0"),
            graph: None,
            node: None,
            invocation: "turn:1/call:policy-guardian",
            operation,
        };
        let grant = AuthenticatedGrantPath {
            issuer: "host:tool-binding",
            issuer_authority_epoch: 1,
            grant_scope: "/d:local/i:owner/p:repo",
            proof_ref: "grant-read-v1",
            subject: GrantSubject::DirectIdentity {
                identity: actor.as_str(),
            },
            restrictions: GrantRestrictions {
                operation: operation.operation,
                source_kind: operation.source_kind,
                source_id: operation.source_id,
                source_epoch: operation.source_epoch,
                effect: operation.effect,
                site: operation.site,
                target_domain: operation.target_domain,
                resource_scope: operation.resource_scope,
            },
        };
        let authorized = aw_policy::resolve_authorized(&context, &[grant], &[]).unwrap();

        let request = PolicyAdmissionRequest {
            session_id: session.id.clone(),
            branch_id: branch.id.clone(),
            writer_epoch,
            turn_id: 1,
            call_id: "policy-guardian".into(),
            canonical_target: "/d:local/i:local/p:repo/a:0/t:1/j:read".into(),
            request_sha256: "a".repeat(64),
            subject: policy_subject(&store, &actor, &session.id),
            policy_revision_sha256: "b".repeat(64),
            authority_sha256: "c".repeat(64),
            candidate_local: authorized.effective().routes().contains(Strategy::Local),
            candidate_delegate_agent: authorized
                .effective()
                .routes()
                .contains(Strategy::DelegateAgent),
            guardian_required: true,
            guardian_identity: Some(identity.clone()),
            guardian_site: Some(identity.inference_executor.clone()),
            approval_scope: None,
            authorized_approvers: Vec::new(),
            approval_expires_at: None,
        };
        let input = AuxiliaryInput {
            kind: aw_agent_core::AuxiliaryKind::Side,
            messages: agent
                .auxiliary_messages(&selected, "Return the JSON admission decision only.")
                .await
                .unwrap(),
            max_output_bytes: 1024,
            timeout: Duration::from_secs(5),
        };

        // Independent native preparation. The parent is unbound and the policy
        // provider receives the original input, never the candidate Context.
        use aw_agent_core::{
            publication, ContextProgram, DecisionPhase, Extension, HookEvent, HookFlow,
            StateContract, StateScope,
        };
        use aw_control::{ComponentBinding, ComponentRef, ComponentRole, HarnessSummary};
        use aw_store::{GuardianSelection, GuardianStateAudience, GuardianStateRelease};
        use aw_store_api::SessionBackend;
        struct NoContext;
        impl ContextProgram for NoContext {
            fn project<'a>(
                &'a self,
                _: aw_agent_core::ContextInput<'a>,
            ) -> aw_agent_core::ContextFuture<'a> {
                panic!("guardian must not run candidate Context")
            }
        }
        struct Steps(Arc<std::sync::Mutex<Vec<DecisionPhase>>>);
        impl Extension for Steps {
            fn name(&self) -> &str {
                "policy-steps"
            }
            fn wants_stage(&self, _: aw_agent_core::HookStage) -> bool {
                true
            }
            fn on_hook<'a>(
                &'a self,
                ctx: aw_agent_core::HookContext<'a>,
                event: HookEvent,
            ) -> aw_agent_core::HookFuture<'a> {
                Box::pin(async move {
                    if let HookEvent::Prompt {
                        input,
                        mut messages,
                    } = event
                    {
                        assert_eq!(ctx.auxiliary_kind, Some(aw_agent_core::AuxiliaryKind::Side));
                        assert!(ctx.tools.is_none() && ctx.continuation.is_none());
                        messages.insert(
                            0,
                            aw_agent_core::Message::text(
                                2,
                                aw_agent_core::Role::System,
                                ctx.released_state_text
                                    .map_or("Selected policy prefix", |text| {
                                        text.lines().next().unwrap()
                                    }),
                            ),
                        );
                        return Ok(HookFlow::Next(Some(HookEvent::Prompt { input, messages })));
                    }
                    let HookEvent::Step {
                        kind: aw_agent_core::DecisionKind::Side,
                        phase,
                        ..
                    } = event
                    else {
                        panic!("unexpected guardian callback")
                    };
                    assert!(
                        ctx.continuation.is_none()
                            && ctx.tools.is_none()
                            && ctx.tool_visibility.is_none()
                            && ctx.released_state_text.is_none()
                    );
                    self.0.lock().unwrap().push(phase);
                    Ok(HookFlow::Next(Some(event)))
                })
            }
        }
        let phases = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut def = crate::actor_owner::fixture_harness_definition();
        let step = ComponentRef {
            role: ComponentRole::Hook,
            ..def.context.clone()
        };
        let prompt = ComponentRef {
            id: "prompt".into(),
            ..step.clone()
        };
        let state = ComponentRef {
            role: ComponentRole::State,
            ..step.clone()
        };
        let contract = StateContract {
            owner: state.owner.clone(),
            namespace: "policy".into(),
            key: "guidance".into(),
            scope: StateScope::SharedService("guardian".into()),
            schema_version: 1,
            semantic_contract: "public-guidance-v1".into(),
        };
        let publisher = Arc::new(publication::channel(None).0);
        def.hooks = Some(vec![step.clone()]);
        def.components.extend([
            ComponentBinding {
                component: step.clone(),
                dependencies: vec![],
            },
            ComponentBinding {
                component: prompt.clone(),
                dependencies: vec![state.clone()],
            },
            ComponentBinding {
                component: state.clone(),
                dependencies: vec![],
            },
        ]);
        let registry = aw_agent_core::ExtensionRegistry::new();
        let root = &def.context;
        let (context_key, strategy, hook, prompt_key, state_key) = registry
            .register(&root.owner, None, |r| {
                Ok((
                    r.context(&root.id, &root.revision, 1, NoContext)?,
                    r.loop_strategy(
                        &root.id,
                        &root.revision,
                        1,
                        aw_agent_core::LoopStrategy::new(Default::default())?,
                    )?,
                    r.hook(&step.id, &step.revision, 1, Steps(phases.clone()))?,
                    r.hook(&prompt.id, &prompt.revision, 1, Steps(phases.clone()))?,
                    r.state(
                        &state.id,
                        &state.revision,
                        1,
                        contract.clone(),
                        publisher.clone(),
                    )?,
                ))
            })
            .unwrap();
        let tools = Arc::new(agent.tool_binding_authority().select_tools(&[]).unwrap());
        let snapshot = registry.snapshot().unwrap();
        let recipient: Arc<dyn Extension> = snapshot.hook(&prompt_key).unwrap();
        let inventory =
            aw_host::FrozenComponents::from_resolved(def.components.clone(), &snapshot, |r| {
                r.context(&def.context, &context_key)?;
                r.loop_strategy(&def.strategy, &strategy)?;
                r.toolset(&def.toolset, &tools)?;
                r.route(&def.route, &selected)?;
                r.hook(&step, &hook)?;
                r.hook(&prompt, &prompt_key)?;
                r.state(&state, &state_key, &contract)?;
                Ok(())
            })
            .unwrap();
        let binding = store
            .agent_binding(&actor, &session.id, &branch.id)
            .unwrap();
        let origin = format!(
            "/d:{}/i:{}/p:{}/a:{}",
            binding.domain_handle,
            binding.identity_handle,
            binding.project_handle,
            binding.agent_handle
        );
        let prepare = |key, def: aw_control::HarnessDefinition| {
            let prepared = inventory
                .prepare(def.clone())
                .unwrap()
                .prepared
                .unwrap()
                .into();
            let receipt = store
                .host_harness_prepare(&actor, &origin, key, def)
                .unwrap();
            (
                HarnessSummary {
                    revision: receipt.revision,
                    digest: receipt.digest,
                },
                prepared,
            )
        };
        let (pin, prepared) = prepare("guardian-steps", def.clone());
        def.hooks = Some(vec![prompt.clone()]);
        let (prompt_pin, prompt_prepared) = prepare("guardian-prompt", def);
        let admission = |request| AdmissionGuardianRequest {
            store: &store,
            actor: &actor,
            request,
            authorized,
            selected: &selected,
            input: &input,
            decision_revision: 4,
        };
        assert!(matches!(
            run_admission_guardian_with_steps(
                admission(request.clone()),
                Some((&pin, &prompt_prepared)),
                pending()
            )
            .await,
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            run_admission_guardian(admission(request.clone()), pending()).await,
            Err(Error::Conflict(_))
        ));
        let step_as_prompt = GuardianSelection {
            candidate: &pin,
            stages: aw_agent_core::AuxiliaryHookStages::PromptAndSteps,
            state: None,
        };
        assert!(
            matches!(
                run_admission_guardian_with_hooks(
                    admission(request.clone()),
                    Some((step_as_prompt, &prepared)),
                    pending()
                )
                .await,
                Err(Error::Conflict(_))
            ),
            "Step-only claim cannot disclose the Prompt"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(phases.lock().unwrap().is_empty());
        let first = run_admission_guardian_with_steps(
            admission(request.clone()),
            Some((&pin, &prepared)),
            pending(),
        )
        .await
        .unwrap();
        assert!(first.guardian_steps_sha256.is_some());
        assert_eq!(first.state, PolicyAdmissionState::Allowed);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            *phases.lock().unwrap(),
            [DecisionPhase::Before, DecisionPhase::After]
        );

        let replay = run_admission_guardian(admission(request.clone()), pending())
            .await
            .unwrap();
        assert_eq!(replay, first);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "matching replay must never invoke the guardian again"
        );

        let mut changed = request.clone();
        changed.policy_revision_sha256 = "d".repeat(64);
        changed.writer_epoch = changed.writer_epoch.saturating_add(1);
        changed.subject.membership_epoch = changed.subject.membership_epoch.saturating_add(1);
        let replay = run_admission_guardian(admission(changed), pending())
            .await
            .unwrap();
        assert_eq!(replay, first);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "changed mutable evidence must recover the paid decision without another guardian"
        );
        assert!(matches!(
            store.policy_admission_consume(
                &session.id,
                &first.id,
                &"d".repeat(64),
                &"c".repeat(64),
                Some(Strategy::Local),
                None,
            ),
            Err(Error::Conflict(_))
        ));

        // Withdraw the target during the paid reply. No After callback, decision,
        // or redispatch even after reopening the original authority.
        *provider.on_reply.lock().unwrap() = Some(Box::new({
            let (store, actor, origin) = (store.clone(), actor.clone(), origin.clone());
            move |_| {
                store
                    .agent_admission(&actor, &origin, aw_store::AgentAdmission::Held, None)
                    .unwrap();
                r#"{"decision":"deny"}"#
            }
        }));
        let mut other = request;
        other.call_id = "guardian-held".into();
        let run = |req| {
            run_admission_guardian_with_steps(admission(req), Some((&pin, &prepared)), pending())
        };
        assert!(matches!(run(other.clone()).await, Err(Error::Conflict(_))));
        let fact = store.policy_admission_claim(other.clone()).unwrap();
        assert_eq!(fact.state, PolicyAdmissionState::GuardianUnknown);
        assert_eq!(fact.guardian_meta.unwrap().usage.output_tokens, Some(7));
        assert!(fact.decision_sha256.is_none());
        store
            .agent_admission(&actor, &origin, aw_store::AgentAdmission::Open, None)
            .unwrap();
        assert!(matches!(run(other.clone()).await, Err(Error::Conflict(_))));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(
            *phases.lock().unwrap(),
            [
                DecisionPhase::Before,
                DecisionPhase::After,
                DecisionPhase::Before
            ]
        );

        // Completed inference with an unattachable decision remains paid and terminal for retry.
        other.call_id = "guardian-malformed".into();
        *provider.on_reply.lock().unwrap() = Some(Box::new(|_| "invalid json"));
        assert!(matches!(run(other.clone()).await, Err(Error::Protocol(_))));
        let fact = store.policy_admission_claim(other.clone()).unwrap();
        assert_eq!(fact.state, PolicyAdmissionState::GuardianSettled);
        assert!(fact.guardian_result_sha256.is_some() && fact.decision_sha256.is_none());
        assert!(matches!(run(other.clone()).await, Err(Error::Conflict(_))));
        assert_eq!(calls.load(Ordering::SeqCst), 3);

        other.call_id = "guardian-prompt".into();
        let public = AuxiliaryInput {
            messages: vec![aw_agent_core::Message::text(
                1,
                aw_agent_core::Role::User,
                "Review this operation",
            )],
            ..input.clone()
        };
        let prompt_selection = GuardianSelection {
            candidate: &prompt_pin,
            ..step_as_prompt
        };
        let publish = |owner: &Arc<publication::Publisher<_>>,
                       request: &PolicyAdmissionRequest,
                       recipient_hook: &Arc<dyn Extension>,
                       provider: &ProviderSelection| {
            GuardianStateRelease::publish(
                owner,
                owner.current().unwrap().as_ref(),
                &store,
                GuardianStateAudience {
                    request,
                    selection: prompt_selection,
                    input: &public,
                    state: &state,
                    contract: &contract,
                    hook: &prompt,
                    recipient_hook,
                    provider,
                },
                "Constrain to read-only\nNot forwarded to provider",
            )
            .unwrap()
        };
        let release =
            |req: &PolicyAdmissionRequest| publish(&publisher, req, &recipient, &selected);
        let with_state =
            async |request,
                   input: &AuxiliaryInput,
                   state: Option<&aw_store::GuardianStateProof>| {
                run_admission_guardian_with_hooks(
                    AdmissionGuardianRequest {
                        input,
                        ..admission(request)
                    },
                    Some((
                        GuardianSelection {
                            state,
                            ..prompt_selection
                        },
                        &prompt_prepared,
                    )),
                    pending(),
                )
                .await
            };
        // Each failure must leave this *same* call fresh for a corrected release.
        assert!(matches!(
            with_state(other.clone(), &public, None).await,
            Err(Error::Denied(_))
        ));
        let substitute = Arc::new(publication::channel(None).0);
        let other_hook: Arc<dyn Extension> = snapshot.hook(&hook).unwrap();
        let other_account = Agent::builder(provider.clone(), AgentOptions::new("fixture", "model"))
            .build()
            .unwrap()
            .provider_accounts()
            .select(&actor, &identity.account_id, &identity.model)
            .unwrap();
        assert_eq!(other_account.identity(), selected.identity());
        for (owner, hook, account) in [
            (&substitute, &recipient, &selected),
            (&publisher, &other_hook, &selected),
            (&publisher, &recipient, &other_account),
        ] {
            let wrong = publish(owner, &other, hook, account);
            assert!(matches!(
                with_state(other.clone(), &public, Some(&wrong)).await,
                Err(Error::Denied(_))
            ));
        }

        let proof = release(&other);
        assert!(
            store
                .policy_admission_claim_with_hooks(
                    other.clone(),
                    Some(GuardianSelection {
                        state: Some(&proof),
                        ..prompt_selection
                    })
                )
                .is_err(),
            "an owner release is not yet a bound native selection"
        );
        // A parent-shaped message list is not a public operation message.
        let mut history = public.clone();
        history.messages.insert(
            0,
            aw_agent_core::Message::text(0, aw_agent_core::Role::System, "parent-only"),
        );
        assert!(matches!(
            with_state(other.clone(), &history, Some(&proof)).await,
            Err(Error::Denied(_))
        ));
        // Even a valid public message must match the release before paid intent.
        let mut changed = public.clone();
        changed.messages[0].content.push('!');
        let mut renumbered = public.clone();
        renumbered.messages[0].id += 1;
        let mut retimed = public.clone();
        retimed.timeout += Duration::from_nanos(1);
        for mismatch in [changed, renumbered, retimed] {
            assert!(matches!(
                with_state(other.clone(), &mismatch, Some(&proof)).await,
                Err(Error::Denied(_))
            ));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        *provider.on_reply.lock().unwrap() = Some(Box::new(|messages| {
            assert_eq!(messages.len(), 2);
            assert_eq!(messages[0].content, "Constrain to read-only");
            assert_eq!(messages[1].content, "Review this operation");
            r#"{"decision":"deny"}"#
        }));
        let projected = with_state(other.clone(), &public, Some(&proof))
            .await
            .unwrap();
        assert_eq!(projected.state, PolicyAdmissionState::Denied);
        assert_eq!(
            projected.guardian_input_sha256.as_deref(),
            Some(public.digest().unwrap().as_str())
        );
        assert_eq!(run(other.clone()).await.unwrap(), projected);
        // Terminal Prompt replay needs neither State nor matching preparation,
        // but it still goes through the original claim's request validation.
        assert_eq!(
            with_state(other.clone(), &public, None).await.unwrap(),
            projected
        );
        let mut malformed = other.clone();
        malformed.writer_epoch = 0;
        assert!(with_state(malformed, &public, None).await.is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 4);

        other.call_id = "guardian-withdrawn-release".into();
        let proof = release(&other);
        *provider.on_reply.lock().unwrap() = Some(Box::new({
            let publisher = publisher.clone();
            move |_| {
                publisher.update(|_| Ok((None, ()))).unwrap();
                r#"{"decision":"allow","route":"local"}"#
            }
        }));
        assert!(matches!(
            with_state(other.clone(), &public, Some(&proof)).await,
            Err(Error::Conflict(_))
        ));
        let fact = store.policy_admission_claim(other.clone()).unwrap();
        assert_eq!(fact.state, PolicyAdmissionState::GuardianUnknown);
        assert_eq!(fact.guardian_meta.unwrap().usage.output_tokens, Some(7));
        assert!(fact.decision_sha256.is_none());
        assert!(matches!(
            with_state(other.clone(), &public, Some(&proof)).await,
            Err(Error::Conflict(_))
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 5);

        other.call_id = "guardian-state-narrow".into();
        let proof = release(&other);
        *provider.on_reply.lock().unwrap() = Some(Box::new(
            |_| r#"{"decision":"narrow","route":"local","narrow_ref":"private-reference"}"#,
        ));
        assert!(matches!(
            with_state(other.clone(), &public, Some(&proof)).await,
            Err(Error::Denied(_))
        ));
        let fact = store.policy_admission_claim(other.clone()).unwrap();
        assert_eq!(fact.state, PolicyAdmissionState::GuardianSettled);
        assert!(fact.narrow_ref.is_none() && fact.decision_sha256.is_none());

        other.call_id = "guardian-stateless-prompt".into();
        *provider.on_reply.lock().unwrap() = Some(Box::new(|messages| {
            assert_eq!(messages.len(), 2);
            assert_eq!(messages[0].content, "Selected policy prefix");
            assert_eq!(messages[1].content, "Review this operation");
            r#"{"decision":"deny"}"#
        }));
        let stateless = async |input: &AuxiliaryInput| {
            run_admission_guardian_with_hooks(
                AdmissionGuardianRequest {
                    input,
                    ..admission(other.clone())
                },
                Some((step_as_prompt, &prepared)),
                pending(),
            )
            .await
        };
        assert!(matches!(stateless(&history).await, Err(Error::Denied(_))));
        let stateless = stateless(&public).await.unwrap();
        assert_eq!(stateless.state, PolicyAdmissionState::Denied);
        assert_eq!(
            stateless.guardian_input_sha256,
            projected.guardian_input_sha256
        );
        assert_eq!(calls.load(Ordering::SeqCst), 7);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn started_guardian_without_decision_never_replays_or_reclaims_under_new_policy() {
        use aw_agent_core::{Agent, AgentOptions, TurnJournal, TurnStart};
        use aw_policy::{
            AuthenticatedGrantPath, Effect, GrantRestrictions, GrantSubject, OperationContext,
            PolicyContext, SourceKind,
        };
        use std::{
            future::pending,
            sync::{
                atomic::{AtomicUsize, Ordering},
                Arc,
            },
            time::Duration,
        };

        let temp = Temp::new();
        let calls = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(GuardianProvider {
            calls: calls.clone(),
            on_reply: Default::default(),
        });
        let mut agent = Agent::builder(provider, AgentOptions::new("fixture", "model"))
            .build()
            .unwrap();
        let actor = agent.actor().clone();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch) = store
            .create(&actor, "policy guardian crash", session_binding())
            .unwrap();
        let (view, handle) = store.activate(&actor, &session.id, &branch.id).unwrap();
        agent
            .load_history(view.history, Some(Arc::new(handle.clone())))
            .unwrap();
        let identity = agent.default_identity().unwrap();
        handle
            .begin(TurnStart {
                turn_id: 1,
                prompt: "gated operation".into(),
                identity: identity.clone(),
            })
            .await
            .unwrap();
        let writer_epoch = store
            .workspace_writer(&actor, None, &session.workspace_id)
            .unwrap()
            .writer_epoch;
        let selected = agent
            .provider_accounts()
            .select(&actor, &identity.account_id, &identity.model)
            .unwrap();

        let operation = OperationContext {
            operation: "tools.fs.read",
            source_kind: SourceKind::Host,
            source_id: "trusted-host",
            source_epoch: 1,
            effect: Effect::Read,
            site: "local",
            target_domain: "d:local",
            resource_scope: "/d:local/i:owner/p:repo",
        };
        let context = PolicyContext {
            actor: actor.as_str(),
            domain: "d:local",
            active_team: None,
            workspace: "/d:local/i:owner/p:repo",
            session: Some("/d:local/i:local/p:repo/a:0"),
            graph: None,
            node: None,
            invocation: "turn:1/call:policy-guardian-crash",
            operation,
        };
        let grant = AuthenticatedGrantPath {
            issuer: "host:tool-binding",
            issuer_authority_epoch: 1,
            grant_scope: "/d:local/i:owner/p:repo",
            proof_ref: "grant-read-crash-v1",
            subject: GrantSubject::DirectIdentity {
                identity: actor.as_str(),
            },
            restrictions: GrantRestrictions {
                operation: operation.operation,
                source_kind: operation.source_kind,
                source_id: operation.source_id,
                source_epoch: operation.source_epoch,
                effect: operation.effect,
                site: operation.site,
                target_domain: operation.target_domain,
                resource_scope: operation.resource_scope,
            },
        };
        let authorized = aw_policy::resolve_authorized(&context, &[grant], &[]).unwrap();
        let request = PolicyAdmissionRequest {
            session_id: session.id.clone(),
            branch_id: branch.id.clone(),
            writer_epoch,
            turn_id: 1,
            call_id: "policy-guardian-crash".into(),
            canonical_target: "/d:local/i:local/p:repo/a:0/t:1/j:read-crash".into(),
            request_sha256: "1".repeat(64),
            subject: policy_subject(&store, &actor, &session.id),
            policy_revision_sha256: "2".repeat(64),
            authority_sha256: "3".repeat(64),
            candidate_local: authorized.effective().routes().contains(Strategy::Local),
            candidate_delegate_agent: authorized
                .effective()
                .routes()
                .contains(Strategy::DelegateAgent),
            guardian_required: true,
            guardian_identity: Some(identity.clone()),
            guardian_site: Some(identity.inference_executor.clone()),
            approval_scope: None,
            authorized_approvers: Vec::new(),
            approval_expires_at: None,
        };
        let input = AuxiliaryInput {
            kind: aw_agent_core::AuxiliaryKind::Side,
            messages: agent
                .auxiliary_messages(&selected, "Return the JSON admission decision only.")
                .await
                .unwrap(),
            max_output_bytes: 1024,
            timeout: Duration::from_secs(5),
        };

        let claimed = store.policy_admission_claim(request.clone()).unwrap();
        let digest = input.digest().unwrap();
        let started = store
            .policy_admission_start_guardian(&session.id, &claimed.id, &digest)
            .unwrap();
        assert_eq!(started.state, PolicyAdmissionState::GuardianStarted);
        assert_eq!(calls.load(Ordering::SeqCst), 0);

        assert!(matches!(
            run_admission_guardian(
                AdmissionGuardianRequest {
                    store: &store,
                    actor: &actor,
                    request: request.clone(),
                    authorized,
                    selected: &selected,
                    input: &input,
                    decision_revision: 4,
                },
                pending::<()>(),
            )
            .await,
            Err(Error::Conflict(_))
        ));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            0,
            "a durable started attempt must never dispatch another guardian on replay"
        );

        let mut changed = request;
        changed.policy_revision_sha256 = "4".repeat(64);
        assert!(matches!(
            run_admission_guardian(
                AdmissionGuardianRequest {
                    store: &store,
                    actor: &actor,
                    request: changed,
                    authorized,
                    selected: &selected,
                    input: &input,
                    decision_revision: 4,
                },
                pending::<()>(),
            )
            .await,
            Err(Error::Conflict(_))
        ));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            0,
            "policy-generation change must not turn the original replay identity into new paid work"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn remote_start_exact_replay_survives_tool_revoke_but_fresh_attempt_denies() {
        use aw_agent_core::{Agent, AgentOptions, ToolSource, TurnJournal, TurnStart};
        use aw_tools::remote_start::{
            RemoteRuntimeLease, RemoteSessionAction, RemoteStartIntent, RemoteStartIssuer,
            REMOTE_START_VERSION,
        };
        use std::sync::{atomic::AtomicUsize, Arc};

        let temp = Temp::new();
        let provider = Arc::new(GuardianProvider {
            calls: Arc::new(AtomicUsize::new(0)),
            on_reply: Default::default(),
        });
        let make_agent = || {
            let mut agent = Agent::builder(provider.clone(), AgentOptions::new("fixture", "model"))
                .build()
                .unwrap();
            agent.register_host_tool(Arc::new(RemoteBashTool)).unwrap();
            agent
        };
        let mut agent = make_agent();
        let actor = agent.actor().clone();
        let authority = agent.tool_binding_authority();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch) = store
            .create(&actor, "remote Start", session_binding())
            .unwrap();
        let (view, handle) = store.activate(&actor, &session.id, &branch.id).unwrap();
        agent
            .load_history(view.history, Some(Arc::new(handle.clone())))
            .unwrap();
        let identity = agent.default_identity().unwrap();
        handle
            .begin(TurnStart {
                turn_id: 1,
                prompt: "remote".into(),
                identity,
            })
            .await
            .unwrap();

        let canonical = "/d:local/i:owner/p:repo/a:0";
        let evidence = AuthenticatedToolGrantEvidence::capture(
            &authority,
            &actor,
            "bash",
            "bash",
            "d:local",
            canonical,
            "/d:local/i:owner/p:repo",
        )
        .unwrap();
        let writer_epoch = store
            .workspace_writer(&actor, None, &session.workspace_id)
            .unwrap()
            .writer_epoch;
        let request_digest = [2u8; 32];
        let request = PolicyAdmissionRequest {
            session_id: session.id.clone(),
            branch_id: branch.id.clone(),
            writer_epoch,
            turn_id: 1,
            call_id: "remote-start".into(),
            canonical_target: canonical.into(),
            request_sha256: "02".repeat(32),
            subject: policy_subject(&store, &actor, &session.id),
            policy_revision_sha256: "04".repeat(32),
            authority_sha256: evidence.authority_sha256(),
            candidate_local: true,
            candidate_delegate_agent: false,
            guardian_required: false,
            guardian_identity: None,
            guardian_site: None,
            approval_scope: None,
            authorized_approvers: Vec::new(),
            approval_expires_at: None,
        };
        let claimed = store.policy_admission_claim(request).unwrap();
        let decided = store
            .policy_admission_record_decision(
                &session.id,
                &claimed.id,
                PolicyDecision {
                    decision: Decision::Allow,
                    revision: 1,
                    route: Some(Strategy::Local),
                    approval_scope: None,
                    narrow_ref: None,
                },
                &"08".repeat(32),
            )
            .unwrap();
        let intent = RemoteStartIntent {
            version: REMOTE_START_VERSION,
            original_invocation_id: "turn:1/call:remote-start".into(),
            turn_id: 1,
            call_id: "remote-start".into(),
            effect_attempt_id: "effect-1".into(),
            operation: "bash".into(),
            canonical_ref: canonical.into(),
            arguments_sha256: [9; 32],
            original_request_sha256: request_digest,
            session_action: RemoteSessionAction::Submit,
            target: RemoteRuntimeLease {
                target_host: "l5".into(),
                target_profile: "default".into(),
                generation: [7; 32],
                issued_at_unix_ms: 1_000,
                expires_at_unix_ms: 61_000,
            },
        };
        let issuer = RemoteStartIssuer {
            client_id: "aw-client".into(),
            trust_epoch: 1,
        };
        let start = |authority: &ToolBindingAuthority, intent| {
            authorize_remote_start(RemoteStartAdmissionRequest {
                store: &store,
                authority,
                actor: &actor,
                evidence: &evidence,
                session: &session.id,
                policy_admission_id: &decided.id,
                current_policy_revision_sha256: &"04".repeat(32),
                current_authority_sha256: &evidence.authority_sha256(),
                selected_route: Strategy::Local,
                authorized_narrow_ref: None,
                intent,
                issuer: issuer.clone(),
            })
        };
        let other = make_agent();
        assert!(matches!(
            start(&other.tool_binding_authority(), intent.clone()),
            Err(Error::Denied(_))
        ));
        assert!(store
            .remote_start_lookup(&actor, &session.id, &intent)
            .unwrap()
            .is_none());
        let first = start(&authority, intent.clone()).unwrap();
        assert_eq!(
            store
                .policy_admission_fact(&actor, &session.id, &decided.id)
                .unwrap()
                .state,
            PolicyAdmissionState::Consumed
        );

        agent
            .revoke_registered_source_tool(&actor, "bash", &ToolSource::trusted_host())
            .unwrap();
        let recovered = recover_remote_start(RemoteStartReplayRequest {
            store: &store,
            actor: &actor,
            session: &session.id,
            policy_admission_id: &decided.id,
            original_invocation_id: &intent.original_invocation_id,
            effect_attempt_id: &intent.effect_attempt_id,
            turn_id: intent.turn_id,
            call_id: &intent.call_id,
            operation: &intent.operation,
            canonical_ref: &intent.canonical_ref,
            arguments_sha256: intent.arguments_sha256,
            original_request_sha256: intent.original_request_sha256,
            session_action: intent.session_action,
        })
        .unwrap()
        .unwrap();
        assert_eq!(recovered, first);

        assert_eq!(start(&authority, intent.clone()).unwrap(), first);

        let mut fresh = intent;
        fresh.effect_attempt_id = "effect-2".into();
        assert!(start(&authority, fresh).is_err());
    }

    #[test]
    fn guardian_wire_is_strict_and_route_names_are_typed() {
        let decision: GuardianDecisionWire =
            serde_json::from_str(r#"{"decision":"ask","route":"local","approval_scope":"/scope"}"#)
                .unwrap();
        assert!(matches!(decision.decision, WireDecision::Ask));
        assert!(matches!(decision.route, Some(WireRoute::Local)));
        assert!(serde_json::from_str::<GuardianDecisionWire>(
            r#"{"decision":"allow","unexpected":true}"#
        )
        .is_err());
        assert!(serde_json::from_str::<GuardianDecisionWire>(
            r#"{"decision":"allow","route":"remote"}"#
        )
        .is_err());
    }
}
