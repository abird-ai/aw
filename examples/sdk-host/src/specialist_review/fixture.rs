use aw_agent_core::{
    AccountDescriptor, Agent, AgentOptions, CompletionFuture, CompletionMeta, DeltaSink, Error,
    InvocationIdentity, Message, PrincipalId, Provider, Result, Usage,
};
use aw_pipeline::{text_sha256, PlannerEvidence, ReviewEvidence, ReviewSourceKind};
use aw_routing::{RoutingMode, RoutingStrategyDefinition, RoutingTargetRef};
use aw_store::{SessionBinding, SessionStore};
use std::{path::Path, sync::Arc};

pub(super) const OBJECTIVE: &str = "Check the release note for the scrollbar fix.";
pub(super) const ROLE: &str = "specialist";
pub(super) const TASK: &str = "Report the scrollbar fix from the release note.";
pub(super) const ANSWER: &str = "The release note identifies the corrected scrollbar.";
pub(super) const POLICY: &str = "Pass only if the specialist identified the corrected scrollbar.";
pub(super) const HUMAN_POLICY: &str = "Require the release owner to approve publication.";
const DESTINATION: &str = "specialist review example in-process provider";

struct Fixture;

impl Provider for Fixture {
    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        model: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            let prompt = &messages
                .last()
                .ok_or(Error::Protocol("missing fixture input"))?
                .content;
            eprintln!("{model} provider call");
            let answer = match model {
                "planner" => {
                    let evidence: PlannerEvidence = serde_json::from_str(prompt)
                        .map_err(|_| Error::Protocol("invalid planner fixture input"))?;
                    if evidence.task != OBJECTIVE
                        || evidence.allowed_roles != [ROLE]
                        || evidence.max_tasks != 1
                    {
                        return Err(Error::Protocol("unexpected planner fixture input"));
                    }
                    serde_json::json!({"tasks": [{"id": "inspect", "role": ROLE, "task": TASK}]})
                        .to_string()
                }
                "specialist" if prompt == TASK => ANSWER.to_owned(),
                "guardian" => {
                    let evidence: ReviewEvidence = serde_json::from_str(prompt)
                        .map_err(|_| Error::Protocol("invalid guardian fixture input"))?;
                    if evidence.source_kind != ReviewSourceKind::Planner
                        || evidence.objective != OBJECTIVE
                        || evidence.evidence != format!("### {ROLE} [inspect]\n{ANSWER}")
                        || evidence.source_sha256 != text_sha256(&evidence.evidence)
                    {
                        return Err(Error::Protocol("unexpected guardian fixture evidence"));
                    }
                    match evidence.policy.as_str() {
                        POLICY => serde_json::json!({
                            "decision": "pass", "reason_code": "verified",
                            "summary": "The specialist identified the corrected scrollbar.",
                        }),
                        HUMAN_POLICY => serde_json::json!({
                            "decision": "needs_human", "reason_code": "publication_approval",
                            "summary": "The release owner must approve publication.",
                        }),
                        _ => return Err(Error::Protocol("unexpected guardian fixture policy")),
                    }
                    .to_string()
                }
                _ => {
                    return Err(Error::Protocol(
                        "unexpected specialist review fixture request",
                    ))
                }
            };
            sink(&answer)?;
            Ok(CompletionMeta {
                finish_reason: "stop".into(),
                usage: Usage {
                    input_tokens: Some(3),
                    output_tokens: Some(2),
                },
            })
        })
    }
}

pub(super) fn parent(actor: &PrincipalId) -> Result<Agent> {
    Agent::builder(Arc::new(Fixture), AgentOptions::new("fixture", ROLE))
        .account(
            AccountDescriptor::personal(
                "fixture",
                actor.clone(),
                "local",
                ["planner", ROLE, "guardian"].map(str::to_owned),
            ),
            actor.clone(),
            "local",
        )
        .build()
}

pub(super) fn binding(dir: &Path) -> SessionBinding {
    SessionBinding {
        working_directory: dir.into(),
        tool_root: dir.into(),
        system_prompt: String::new(),
        profile_hint: "fixture".into(),
        model_hint: ROLE.into(),
        destination_fingerprint: text_sha256(DESTINATION),
    }
}

pub(super) fn strategy(
    store: &SessionStore,
    role: &str,
    identity: &InvocationIdentity,
) -> Result<String> {
    let revision = store.routing_strategy_define(
        &identity.actor,
        RoutingStrategyDefinition {
            name: format!("example-{role}"),
            role: role.into(),
            mode: RoutingMode::Fixed,
            fixed_target: Some(role.into()),
            classifier: None,
            candidates: vec![RoutingTargetRef {
                id: role.into(),
                account_id: identity.account_id.clone(),
                model: identity.model.clone(),
                destination_fingerprint: text_sha256(DESTINATION),
                description: format!("In-process {role} fixture"),
            }],
        },
    )?;
    Ok(revision.revision_id)
}
