use super::{
    bind_fixture_node, binding,
    fork_issuer::{Hop, Recipient, Slot, TestBudget, TERMINAL_TERMS},
    trust_fixture_peer,
};
use aw_agent_core::{Error, PrincipalId, ProviderSelection};
use aw_store_sqlite::{
    sponsored_fork::{settle, Funding, OnwardGrant, Placement, Side},
    ActorInputAdmission, BranchInfo, SessionStore,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::sync::{atomic::Ordering, Arc};

pub(super) struct Middle<'a> {
    pub store: &'a SessionStore,
    pub owner: &'a PrincipalId,
    pub placement: Placement<'a>,
    pub workspace_name: &'a str,
    pub input: &'a ActorInputAdmission,
    pub funding: &'a Arc<Funding>,
}
impl Middle<'_> {
    pub(super) async fn check_onward(
        &self,
        hop: Hop,
        issuer: &Arc<TestBudget>,
        selection: &ProviderSelection,
        input_for: impl Fn(&SessionStore, &PrincipalId, &str, &str, &BranchInfo) -> ActorInputAdmission,
    ) {
        let (b, bob, source) = (self.store, self.owner, self.placement);
        let c = SessionStore::in_memory().unwrap();
        let carol = PrincipalId::new("terminal-admin").unwrap();
        let node_c = bind_fixture_node(&c, 33);
        trust_fixture_peer(b, 33, "terminal");
        trust_fixture_peer(&c, 32, "partner");
        let intent = format!("{:x}", Sha256::digest(b"terminal fork"));
        let store_b = b.store_id().unwrap();
        let store_c = c.store_id().unwrap();
        let create = |operation: &str, parent: &str, branch: &str| {
            let reference = b
                .begin_remote_session_ref(
                    bob,
                    operation,
                    &intent,
                    source.workspace_id,
                    Some(parent),
                    &node_c,
                )
                .unwrap();
            let child = c
                .create_peer_session_idempotent(
                    &carol,
                    &store_b,
                    source.domain_id,
                    source.workspace_id,
                    self.workspace_name,
                    source.node_id,
                    Some(parent),
                    Some(branch),
                    &reference.operation_id,
                    &intent,
                    "terminal",
                    binding(),
                )
                .unwrap();
            b.resolve_remote_session_ref(
                bob,
                &reference.id,
                &store_c,
                &child.workspace.id,
                &child.session.id,
                &child.branch.id,
            )
            .unwrap();
            (reference, child)
        };
        let (reference, child) = create(
            "fork-terminal",
            &self.input.session_id,
            &self.input.branch_id,
        );
        let dest = Placement {
            authority_store_id: &store_c,
            domain_id: &child.workspace.domain_id,
            workspace_id: &child.workspace.id,
            node_id: &node_c,
        };
        let grant = OnwardGrant {
            id: "terminal-review",
            revision: 4,
            terms_sha256: Sha256::digest(if hop == Hop::BroaderTerms {
                b"period=July;max_credits=21;until=Saturday;onward=none"
            } else {
                TERMINAL_TERMS
            })
            .into(),
        };
        let offer = self.funding.onward(dest, grant).unwrap();
        let issue = |store: &SessionStore,
                     owner: &PrincipalId,
                     local: Placement<'_>,
                     peer: Placement<'_>,
                     direction,
                     side: Side| {
            let federation = store
                .create_domain_federation(
                    owner,
                    Some(local.domain_id),
                    peer.node_id,
                    peer.domain_id,
                    direction,
                    offer.federation_scope().unwrap(),
                    json!([side.action()]),
                    false,
                    false,
                )
                .unwrap();
            store
                .issue_federation_lease(owner, &federation.id, 60)
                .unwrap()
        };
        let export = issue(b, bob, source, dest, "outbound", Side::Source);
        let accept = issue(&c, &carol, dest, source, "inbound", Side::Destination);
        let recipient_for = |child: &aw_store_sqlite::PeerSessionPlacement| {
            let mut input = input_for(
                &c,
                &carol,
                &child.workspace.id,
                &child.session.id,
                &child.branch,
            );
            let recipient = Recipient::new(&carol, &child.session.id, input.writer_epoch);
            input.sender = recipient.label();
            input.target = recipient.label();
            (input, recipient)
        };
        let (input, recipient) = recipient_for(&child);
        let bind = |proposal: &aw_store_sqlite::sponsored_fork::OnwardOffer<'_>| {
            proposal
                .funding(
                    &export.id,
                    &reference.id,
                    (&c, &accept.id),
                    &carol,
                    input.clone(),
                )
                .unwrap()
        };
        let funded = bind(&offer);
        assert!(
            matches!(
                funded.prepare_input(),
                Err(Error::Denied("issuer has no matching terminal grant"))
            ),
            "two downstream leases are not a spending grant"
        );
        // Changing the issuer revision requires different downstream leases and issuer authority.
        let changed = self
            .funding
            .onward(
                dest,
                OnwardGrant {
                    revision: 5,
                    ..grant
                },
            )
            .unwrap();
        assert_ne!(
            changed.federation_scope().unwrap(),
            offer.federation_scope().unwrap()
        );
        issuer.set_terminal(Some(offer.terms().commitment().unwrap()));
        assert!(bind(&changed).prepare_input().is_err());
        if hop == Hop::Run {
            assert!(
                offer
                    .funding(
                        &export.id,
                        &reference.id,
                        (&c, &export.id),
                        &carol,
                        input.clone()
                    )
                    .unwrap()
                    .prepare_input()
                    .is_err(),
                "B's export cannot stand in for C's acceptance"
            );
        }
        let prepared = funded.prepare_input();
        if matches!(
            hop,
            Hop::ExportDenied | Hop::AcceptanceDenied | Hop::BroaderTerms | Hop::ParentCancelled
        ) {
            let expected = match hop {
                Hop::ExportDenied => "source federation forbids re-delegation",
                Hop::AcceptanceDenied => "destination federation forbids re-delegation",
                Hop::ParentCancelled => "parent Run cannot authorize fresh onward spend",
                _ => "issuer has no matching terminal grant",
            };
            assert!(matches!(prepared,Err(Error::Denied(reason)) if reason==expected));
            assert!(c
                .actor_input_fact(&carol, &child.session.id, &input.request_id)
                .is_err());
            assert_eq!(issuer.state(), None);
            return;
        }
        if hop == Hop::Run {
            let (other, branch) = b
                .create_in_workspace(
                    bob,
                    "other",
                    binding(),
                    Some(source.domain_id),
                    Some(source.workspace_id),
                    None,
                )
                .unwrap();
            let (wrong_ref, wrong_child) = create("other-parent", &other.id, &branch.id);
            let (wrong_input, _) = recipient_for(&wrong_child);
            let wrong = offer
                .funding(
                    &export.id,
                    &wrong_ref.id,
                    (&c, &accept.id),
                    &carol,
                    wrong_input,
                )
                .unwrap();
            assert!(matches!(
                wrong.prepare_input(),
                Err(Error::Denied(
                    "onward grant belongs to a different parent Input"
                ))
            ));
        }
        let binding = prepared.unwrap().sponsorship.unwrap();
        assert_eq!(
            binding.issuer_store,
            offer.terms().parent.source.authority_store_id
        );
        assert_eq!(binding.source_store, store_b);
        assert_eq!(binding.offer_sha256, offer.terms().commitment().unwrap());
        let lineage = binding.onward.unwrap();
        assert_eq!(
            lineage.parent_input_sha256,
            offer.terms().parent_input_sha256
        );
        assert_eq!(lineage.grant_id, grant.id);
        assert!(matches!(
            funded.onward(source, grant),
            Err(Error::Denied("onward funding is terminal"))
        ));
        if matches!(hop, Hop::ParentRevoked | Hop::GrantRevoked) {
            if hop == Hop::GrantRevoked {
                issuer.set_terminal(None);
            } else {
                b.revoke_session_participation(
                    bob,
                    &self.input.session_id,
                    &selection.identity().actor,
                )
                .unwrap();
            }
            assert!(matches!(
                funded.advance(aw_store_sqlite::InputAdmissionState::Prepared),
                Err(Error::Denied(_))
            ));
            assert_eq!(
                c.actor_input_fact(&carol, &input.session_id, &input.request_id)
                    .unwrap()
                    .state,
                aw_store_sqlite::InputAdmissionState::Prepared
            );
            assert_eq!(issuer.state(), None);
            return;
        }
        let turn = recipient.drive(&carol, &input, selection, &c, funded).await;
        if hop == Hop::Withdraw {
            assert!(!issuer.called.load(Ordering::Acquire));
            assert_eq!(issuer.state(), Some(Slot::Held));
            assert!(matches!(
                settle(
                    issuer.as_ref(),
                    &c,
                    &carol,
                    &child.session.id,
                    &input.request_id,
                    1
                ),
                Err(Error::Conflict(_))
            ));
            assert!(turn.is_err() || turn.unwrap().outcome == aw_agent_core::Outcome::Failed);
        } else {
            let turn = turn.unwrap();
            assert_eq!(turn.outcome, aw_agent_core::Outcome::Completed);
            assert_eq!(turn.invocations.len(), 1);
            assert_eq!(&turn.invocations[0].identity, selection.identity());
            assert_eq!(turn.answer, "funded review");
            let (sibling_ref, sibling) = create(
                "fork-sibling",
                &self.input.session_id,
                &self.input.branch_id,
            );
            let (si, sr) = recipient_for(&sibling);
            let sf = offer
                .funding(
                    &export.id,
                    &sibling_ref.id,
                    (&c, &accept.id),
                    &carol,
                    si.clone(),
                )
                .unwrap();
            sf.prepare_input().unwrap();
            let blocked = sr.drive(&carol, &si, selection, &c, sf).await;
            let reason = match blocked {
                Ok(turn) => {
                    assert_eq!(turn.outcome, aw_agent_core::Outcome::Failed);
                    assert!(turn.invocations.is_empty());
                    turn.error.unwrap()
                }
                Err(e) => e.to_string(),
            };
            assert!(reason.contains("terminal grant exhausted"), "{reason}");
            b.revoke_federation_lease(bob, &export.id).unwrap();
            settle(
                issuer.as_ref(),
                &c,
                &carol,
                &child.session.id,
                &input.request_id,
                1,
            )
            .unwrap();
            assert_eq!(issuer.state(), Some(Slot::Charged));
        }
    }
}
