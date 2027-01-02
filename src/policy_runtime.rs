//! Admission and exact replay of source-fenced Remote Start operations.

use aw_agent_core::{tool::ToolBindingAuthority, Error, PrincipalId, Result};
use aw_host::AuthenticatedToolGrantEvidence;
use aw_policy::Strategy;
use aw_store::{RemoteStartPolicyAdmission, SessionStore};
use aw_tools::remote_start::{
    RemoteSessionAction, RemoteStartAuthorization, RemoteStartIntent, RemoteStartIssuer,
    RemoteStartSource,
};

fn decode_sha256(value: &str) -> Result<[u8; 32]> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(Error::Denied("invalid remote Start authority digest"));
    }
    let mut out = [0u8; 32];
    for (index, pair) in value.as_bytes().as_chunks::<2>().0.iter().enumerate() {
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
        if existing.provenance.policy_admission_id != policy_admission_id {
            return Err(Error::Conflict(
                "remote Start replay requires its original policy admission",
            ));
        }
        store
            .policy_admission_fact(actor, session, &existing.provenance.policy_admission_id)?
            .request
            .require_current_policy()?;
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use aw_policy::{Decision, PolicyDecision};
    use aw_store::{
        PolicyAdmissionRequest, PolicyAdmissionState, PolicyAdmissionSubject,
        SessionParticipationAction,
    };

    struct Temp(std::path::PathBuf);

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

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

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

    struct RemoteBashTool;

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

    #[tokio::test]
    async fn remote_start_exact_replay_survives_tool_revoke_but_fresh_attempt_denies() {
        use aw_agent_core::{Agent, AgentOptions, ToolSource, TurnJournal, TurnStart};
        use aw_tools::remote_start::{
            RemoteRuntimeLease, RemoteSessionAction, RemoteStartIntent, RemoteStartIssuer,
            REMOTE_START_VERSION,
        };
        use std::sync::Arc;

        let temp = Temp::new();
        let provider = Arc::new(crate::UnconfiguredProvider);
        let make_agent = || {
            let mut agent = Agent::builder()
                .model(provider.clone(), AgentOptions::new("fixture", "model"))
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
            .begin(
                TurnStart {
                    turn_id: 1,
                    prompt: "remote".into(),
                    identity,
                }
                .into(),
            )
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
}
