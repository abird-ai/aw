//! AW-P6-8C: bounded review UI/SDK projection and *explicit current-owner*
//! human decision facade over the original Phase50 guardian `review_human_approvals`.
//! No new approval store, Model/Hook-granted approver, release shortcut,
//! provider executor, browser cookie-to-Session inference, or durable replay.
//! The existing authenticated `aw review list/show/approve/deny` CLI owns its
//! original human user principal; this host adapter narrows further to one
//! currently bound Runtime Actor/Session/branch and immutable source digest.
use crate::{actor_owner::Service, Error, Result};
use aw_store::{PendingReviewApproval, ReviewApprovalInfo, SessionStore};
use serde::{Deserialize, Serialize};

pub use aw_store::MAX_PENDING_REVIEW_APPROVALS as MAX_VISIBLE_REVIEWS;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuardianApprovalCard {
    pub review_id: String,
    pub session_id: String,
    pub branch_id: String,
    pub turn_id: u64,
    pub evidence_sha256: String,
    pub guardian_reason: String,
    pub guardian_summary: String,
    pub state: String,
    pub requested_at: i64,
}
fn sanitized(text: &str) -> String {
    crate::presentation::safe_text(text)
        .chars()
        .take(256)
        .filter(|c| !c.is_control())
        .collect()
}
/// This is presentation data; the guardian verdict is untrusted evidence,
/// NOT a policy grant. Never render raw policy/evidence/Account/Tool content.
fn card(session: &str, branch: &str, review: PendingReviewApproval) -> GuardianApprovalCard {
    GuardianApprovalCard {
        review_id: review.review_id,
        session_id: session.into(),
        branch_id: branch.into(),
        turn_id: review.turn_id,
        evidence_sha256: review.evidence_sha256,
        guardian_reason: sanitized(&review.verdict.reason_code),
        guardian_summary: sanitized(&review.verdict.summary),
        state: "waiting".into(),
        requested_at: review.requested_at,
    }
}
fn binding(owner: &Service) -> Result<(&aw_agent_core::PrincipalId, &str, &str)> {
    owner.verify_rpc_state()?;
    let (principal, session, branch, _, _) = owner.bound_peer_scope();
    Ok((principal, session, branch))
}
/// Native authenticated owner/CLI presentation of only one exact selected
/// Session and canonical Branch. This does NOT create the Actor owner runtime:
/// it reuses original local user identity and review authorization in Store.
/// Decisions still require original `aw review approve/deny` or the stricter
/// generation-bound host `decide` path; a raw browser cannot invoke either.
pub fn pending_for_user(
    store: &SessionStore,
    principal: &aw_agent_core::PrincipalId,
    session: &str,
    branch: &str,
) -> Result<Vec<GuardianApprovalCard>> {
    Ok(store
        .pending_review_approvals(principal, session, branch)?
        .into_iter()
        .map(|review| card(session, branch, review))
        .collect())
}

pub fn pending(store: &SessionStore, owner: &Service) -> Result<Vec<GuardianApprovalCard>> {
    let (principal, session, branch) = binding(owner)?;
    let cards = pending_for_user(store, principal, session, branch)?;
    owner.verify_rpc_state()?;
    Ok(cards)
}
pub fn inspect(
    store: &SessionStore,
    owner: &Service,
    review_id: &str,
) -> Result<GuardianApprovalCard> {
    let (principal, session, branch) = binding(owner)?;
    let status = store.review_status(principal, review_id)?;
    if status.operation.parent_session_id != session || status.operation.parent_branch_id != branch
    {
        return Err(Error::Denied(
            "guardian review belongs to another parent branch or Session",
        ));
    }
    let op = status.operation;
    let approval = status.approval.ok_or(Error::Denied(
        "guardian review is not requesting human approval",
    ))?;
    if op.state != "waiting_human" || approval.state != "waiting" || op.parent_turn_id == 0 {
        return Err(Error::Denied(
            "guardian review is not currently awaiting this human",
        ));
    }
    let result = card(
        session,
        branch,
        PendingReviewApproval {
            review_id: op.id,
            turn_id: op.parent_turn_id,
            evidence_sha256: op.source_sha256,
            verdict: op.verdict.ok_or(Error::Storage(
                "human-review guardian has no immutable verdict",
            ))?,
            requested_at: approval.created_at,
        },
    );
    owner.verify_rpc_state()?;
    Ok(result)
}
/// Reuse the ORIGINAL guardian's atomic user-authorized `review_decide_human`.
/// The current user must compare the exact immutable source SHA that was
/// visually reviewed. A decision is not evidence release or permission to run
/// Process/Tool/Model; `review_release` remains a separate original gate.
pub fn decide(
    store: &SessionStore,
    owner: &Service,
    review_id: &str,
    expected_evidence_sha256: &str,
    approve: bool,
) -> Result<ReviewApprovalInfo> {
    if expected_evidence_sha256.len() != 64
        || !expected_evidence_sha256
            .bytes()
            .all(|b| b.is_ascii_hexdigit())
    {
        return Err(Error::Denied(
            "guardian decision requires exact current source SHA256",
        ));
    }
    let observed = inspect(store, owner, review_id)?;
    if observed.evidence_sha256 != expected_evidence_sha256 {
        return Err(Error::Conflict(
            "reviewed guardian source digest changed; reload approval",
        ));
    }
    let (principal, _, _) = binding(owner)?;
    store.review_decide_human(principal, review_id, approve)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aw_p6_8c_guardian_view_does_not_promote_verdict_or_tool_policy() {
        // Typed JSON views cannot contain arbitrary provider routes, tools or
        // remote grant fields; the original operation carries those privately.
        let view = GuardianApprovalCard {
            review_id: "rev_1".into(),
            session_id: "s_1".into(),
            branch_id: "b_1".into(),
            turn_id: 2,
            evidence_sha256: "a".repeat(64),
            guardian_reason: sanitized("needs_human\u{202e}spoof"),
            guardian_summary: sanitized("untrusted\nmodel suggestion"),
            state: "waiting".into(),
            requested_at: 10,
        };
        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(json.as_object().unwrap().len(), 9);
        assert!(!json.to_string().contains("\u{202e}"));
        assert!(!json.to_string().contains("\n"));
        assert!(
            serde_json::from_value::<GuardianApprovalCard>(serde_json::json!({
                "review_id":"rev_1","session_id":"s_1","branch_id":"b_1","turn_id":2,
                "evidence_sha256":"a".repeat(64),"guardian_reason":"review",
                "guardian_summary":"human","state":"waiting","requested_at":10,
                "tool_grant":"bash"
            }))
            .is_err()
        );
    }
}
