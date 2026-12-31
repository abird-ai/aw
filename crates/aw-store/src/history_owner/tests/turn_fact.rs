use super::*;

fn reference(store: &SessionStore, branch: &crate::BranchInfo) -> String {
    agent_owner::canonical_ref(
        &store.connection().unwrap(),
        agent_owner::AgentKey::new(&branch.session_id, &branch.id),
    )
    .unwrap()
}

fn fact(
    store: &SessionStore,
    actor: &PrincipalId,
    origin: &str,
    target: &str,
    turn: u64,
) -> Result<CommittedTurnFact> {
    store.committed_turn_fact(actor, origin, &format!("{target}/t:{turn}"))
}

fn unavailable(result: Result<CommittedTurnFact>) {
    assert!(
        matches!(
            result,
            Err(Error::Denied("committed Turn fact unavailable"))
        ),
        "{result:?}"
    );
}

#[tokio::test]
async fn committed_turn_fact_follows_nodes_not_sealers_or_ordinals() {
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let (s, main) = store.create(&actor, "main", binding()).unwrap();
    let main_ref = reference(&store, &main);
    let (_, journal) = store.activate(&actor, &s.id, &main.id).unwrap();
    start_turn(&journal, &actor, 1).await;
    unavailable(fact(&store, &actor, &main_ref, &main_ref, 1));
    finish_turn(&journal, &actor, 1).await;
    let first = fact(&store, &actor, &main_ref, &main_ref, 1).unwrap();
    assert!(!first.inherited);
    assert_eq!(first.turn_ref, format!("{main_ref}/t:1"));
    assert_eq!(first.provenance.as_ref().unwrap().original_agent, main_ref);
    assert_eq!(first.provenance.as_ref().unwrap().actor, actor);
    // Expose only ordinal fields in SQLite. Metadata is still resolvable;
    // the real result reader must fail, not silently accept this fixture.
    store.connection().unwrap().execute_batch("CREATE TEMP VIEW nodes AS
        SELECT seq,id,session_id,parent_id,kind,actor,created_at,
          json_object('id',json_extract(payload,'$.id'),'turn_id',json_extract(payload,'$.turn_id')) AS payload
        FROM main.nodes").unwrap();
    assert_eq!(
        fact(&store, &actor, &main_ref, &main_ref, 1).unwrap(),
        first
    );
    assert!(store
        .agent_turn_get(&actor, &main_ref, &first.turn_ref)
        .is_err());
    store
        .connection()
        .unwrap()
        .execute_batch("DROP VIEW temp.nodes")
        .unwrap();
    let fork = store
        .fork(&actor, &s.id, "legacy", &journal.branch().unwrap().head)
        .unwrap();
    let fork_ref = reference(&store, &fork);
    let (_, extension) = store.activate(&actor, &s.id, &fork.id).unwrap();
    start_turn(&extension, &actor, 2).await;
    finish_turn(&extension, &actor, 2).await;
    unavailable(fact(&store, &actor, &main_ref, &main_ref, 2));
    let second = fact(&store, &actor, &main_ref, &fork_ref, 2).unwrap();
    let (sealed, slice) = store
        .create_agent_from_agent_history(
            &actor,
            &s.id,
            &fork.id,
            "mixed",
            binding(),
            AgentHistoryForkAccess::Private,
        )
        .unwrap();
    let slice_ref = reference(&store, &slice);
    let (_, third) = store.activate(&actor, &sealed.id, &slice.id).unwrap();
    start_turn(&third, &actor, 3).await;
    finish_turn(&third, &actor, 3).await;
    let (_, nested) = store
        .create_agent_from_agent_history(
            &actor,
            &sealed.id,
            &slice.id,
            "nested",
            binding(),
            AgentHistoryForkAccess::Private,
        )
        .unwrap();
    let nested_ref = reference(&store, &nested);
    {
        // The first seal fits exactly. Finding its Turn in a chained seal cannot
        // short-circuit verification of the remaining directory or reset the cap.
        let c = store.connection().unwrap();
        let size: usize = c
            .query_row(
                "SELECT count(*) FROM history_span_nodes h
            JOIN history_bases b ON b.local_span_id=h.span_id
            JOIN history_grants g ON g.base_id=b.base_id WHERE g.destination_agent_ref=?1",
                [&slice_ref],
                |r| r.get(0),
            )
            .unwrap();
        let lookup = |b: &crate::BranchInfo| {
            turn_children::sealed_prefix_member(
                &c,
                &actor,
                agent_owner::AgentKey::new(&b.session_id, &b.id),
                1,
                size,
                &|| Ok(()),
            )
        };
        assert!(lookup(&slice).unwrap().is_some());
        assert!(matches!(lookup(&nested), Err(Error::Limit(_))));
    }
    // Same ordinal, prompt and answer, different execution and final node.
    start_turn(&journal, &actor, 3).await;
    finish_turn(&journal, &actor, 3).await;
    let different = fact(&store, &actor, &main_ref, &main_ref, 3).unwrap();
    let local = fact(&store, &actor, &main_ref, &slice_ref, 3).unwrap();
    assert_ne!(local.history_fact_id, different.history_fact_id);
    let changes_before = store.connection().unwrap().total_changes();
    for (turn, original, target) in [
        (1, &first, &fork_ref),
        (1, &first, &slice_ref),
        (1, &first, &nested_ref),
        (2, &second, &slice_ref),
        (2, &second, &nested_ref),
        (3, &local, &nested_ref),
    ] {
        let inherited = fact(&store, &actor, &main_ref, target, turn).unwrap();
        assert!(inherited.inherited);
        assert_eq!(inherited.turn_ref, format!("{target}/t:{turn}"));
        assert_eq!(inherited.history_fact_id, original.history_fact_id);
        assert_eq!(inherited.provenance, original.provenance);
    }
    assert_eq!(store.connection().unwrap().total_changes(), changes_before);
    assert!(store
        .committed_turn_fact(&actor, &main_ref, &format!("{nested_ref}/t:01"))
        .is_err());
    assert!(store
        .committed_turn_fact(&actor, &main_ref, &first.history_fact_id)
        .is_err());
    store
        .connection()
        .unwrap()
        .execute(
            "UPDATE store_meta SET value='2' WHERE key='restore_generation'",
            [],
        )
        .unwrap();
    assert_eq!(
        fact(&store, &actor, &main_ref, &main_ref, 1).unwrap(),
        first
    );
}

#[tokio::test]
async fn committed_turn_outcome_needs_neither_answer_nor_provenance() {
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let (s, b) = store.create(&actor, "active reader", binding()).unwrap();
    let agent = reference(&store, &b);
    let (_, journal) = store.activate(&actor, &s.id, &b.id).unwrap();
    start_turn(&journal, &actor, 1).await;
    finish_turn(&journal, &actor, 1).await;
    start_turn(&journal, &actor, 2).await;
    let cancel = aw_agent_core::CancellationToken::new();
    let read =
        |turn| store.committed_turn_outcome(&actor, &agent, &format!("{agent}/t:{turn}"), &cancel);
    store.connection().unwrap().execute_batch("CREATE TEMP VIEW nodes AS
        SELECT seq,id,session_id,parent_id,kind,json('not-json') AS actor,json('not-json') AS created_at,
        json_object('id',json_extract(payload,'$.id'),'turn_id',json_extract(payload,'$.turn_id'),
                    'outcome',json_extract(payload,'$.outcome')) AS payload FROM main.nodes").unwrap();
    let before = store.connection().unwrap().total_changes();
    assert_eq!(read(1).unwrap(), Outcome::Completed);
    assert!(matches!(read(2), Err(Error::Denied(_)))); // running, not a final outcome
    assert!(store
        .agent_turn_get(&actor, &agent, &format!("{agent}/t:1"))
        .is_err());
    unavailable(fact(&store, &actor, &agent, &agent, 1));
    cancel.cancel();
    assert!(matches!(read(1), Err(Error::Cancelled)));
    assert_eq!(before, store.connection().unwrap().total_changes());
}

#[tokio::test]
async fn committed_turn_fact_separates_prefix_access_from_original_attribution() {
    use aw_agent_core::input_history::{Origin, Source, View};
    use std::sync::Arc;

    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let reader = PrincipalId::new("point-reader").unwrap();
    let (s, main) = store.create(&owner, "private", binding()).unwrap();
    let (_, journal) = store.activate(&owner, &s.id, &main.id).unwrap();
    let source = Source::new(Origin::Automation)
        .with_tags(["private:original".into()])
        .unwrap();
    let start = TurnStart {
        turn_id: 1,
        prompt: "seed".into(),
        identity: identity(&owner),
    };
    journal
        .begin(aw_agent_core::TurnAdmission::from(start).with_source(source.clone()))
        .await
        .unwrap();
    finish_turn(&journal, &owner, 1).await;
    let group = store
        .create_principal_group(&owner, None, "point readers", &[])
        .unwrap();
    let (d, fork) = store
        .create_agent_from_agent_history(
            &owner,
            &s.id,
            &main.id,
            "shared facts",
            binding(),
            AgentHistoryForkAccess::Custom(vec![crate::AgentCreateAccessGrant {
                principal: group.reference.clone(),
                permissions: crate::AgentPermissions::VIEW_ONLY,
            }]),
        )
        .unwrap();
    let fork_ref = reference(&store, &fork);
    let source_ref = reference(&store, &main);
    let get = || fact(&store, &reader, &fork_ref, &fork_ref, 1);
    let cancel = aw_agent_core::CancellationToken::new();
    let outcome = |origin: &str| {
        store.committed_turn_outcome(&reader, origin, &format!("{fork_ref}/t:1"), &cancel)
    };
    let members = |who: &[PrincipalId], rev| {
        store
            .edit_principal_group(
                &owner,
                Some(&group.domain_handle),
                &group.principal_handle,
                None,
                Some(who),
                rev,
            )
            .unwrap()
            .rev
    };
    let inherited =
        || inherited_outcome_in(&store.connection().unwrap(), &reader, &d.id, &fork.id, 1).unwrap();
    let added = members(std::slice::from_ref(&reader), group.rev);
    assert_eq!(inherited().unwrap().0, Outcome::Completed);
    store.grant(&owner, &d.id, &reader, Some(false)).unwrap();
    let (view, handle) = store.activate(&reader, &d.id, &fork.id).unwrap();
    let handle = Arc::new(handle);
    let mut agent = crate::input_history::tests::new_agent().unwrap();
    let mut check_input = |expected: &Source| {
        agent
            .load_history(view.history.clone(), Some(handle.clone()))
            .unwrap();
        let input = agent
            .input_history()
            .select(agent.turns(), View::All)
            .next()
            .unwrap();
        assert_eq!(input.source.origin(), expected.origin());
        assert_eq!(input.source.tags(), expected.tags());
    };
    // Destination View isn't the private owner's search authority.
    assert!(matches!(
        handle.read_owned_input_history(),
        Err(Error::Denied(_))
    ));
    let unknown = Source::default();
    check_input(&unknown); // destination only
    store.grant(&owner, &s.id, &reader, Some(false)).unwrap();
    check_input(&unknown); // original node, but no original Agent View
    store.grant(&owner, &s.id, &reader, None).unwrap();
    let original = fact(&store, &owner, &source_ref, &source_ref, 1).unwrap();
    let redacted = get().unwrap();
    assert_eq!(redacted.history_fact_id, original.history_fact_id);
    assert!(redacted.inherited && redacted.provenance.is_none());
    assert_eq!(outcome(&fork_ref).unwrap(), Outcome::Completed);
    assert!(matches!(outcome(&source_ref), Err(Error::Denied(_))));
    // The withheld provenance must not even fetch the immutable node actor.
    store.connection().unwrap().execute_batch("CREATE TEMP VIEW nodes AS
        SELECT seq,id,session_id,parent_id,kind,json('not-json') AS actor,created_at,payload FROM main.nodes").unwrap();
    assert_eq!(get().unwrap(), redacted);
    unavailable(fact(&store, &owner, &source_ref, &source_ref, 1));
    store
        .connection()
        .unwrap()
        .execute_batch("DROP VIEW temp.nodes")
        .unwrap();
    unavailable(fact(&store, &reader, &source_ref, &fork_ref, 1)); // origin View also mandatory
    unavailable(fact(&store, &reader, &fork_ref, &source_ref, 1));
    let rev = store
        .agent_public_revision(&owner, &s.id, &main.id)
        .unwrap();
    store
        .set_agent_collaboration_access(
            &owner,
            &s.id,
            &main.id,
            &reader,
            crate::SessionParticipationPermissions {
                view: true,
                ..Default::default()
            },
            rev,
        )
        .unwrap();
    assert_eq!(
        get().unwrap(),
        redacted,
        "source Agent View alone does not release original-node attribution"
    );
    check_input(&unknown);
    store.grant(&owner, &s.id, &reader, Some(false)).unwrap();
    assert_eq!(get().unwrap().provenance, original.provenance);
    check_input(&source);
    let before_revoke = inherited().unwrap().1;
    let removed = members(&[], added);
    unavailable(get()); // source access cannot replace destination authority
    assert_eq!(inherited(), None);
    members(std::slice::from_ref(&reader), removed);
    let (snapshot, after_regrant) = inherited().unwrap();
    assert_eq!(snapshot, Outcome::Completed);
    assert_ne!(before_revoke, after_regrant);
    assert_eq!(get().unwrap().provenance, original.provenance);
    store.grant(&owner, &s.id, &reader, None).unwrap();
    assert_eq!(get().unwrap(), redacted);
    check_input(&unknown);
    // Keep the View: a missing exact HistoryGrant must not release even an ID.
    store.connection().unwrap().execute("UPDATE agent_state_current SET history_grant_id=NULL WHERE session_id=?1 AND branch_id=?2",params![d.id,fork.id]).unwrap();
    assert!(matches!(outcome(&fork_ref), Err(Error::Denied(_))));
    unavailable(get());
}

#[tokio::test]
async fn committed_turn_fact_never_adopts_a_remapped_import() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let (s, b) = store.create(&owner, "source", binding()).unwrap();
    let (_, journal) = store.activate(&owner, &s.id, &b.id).unwrap();
    start_turn(&journal, &owner, 1).await;
    finish_turn(&journal, &owner, 1).await;
    let archive = store.export_jsonl(&owner, &s.id).unwrap();
    let (d, copy) = store.import_jsonl(&owner, &archive, binding()).unwrap();
    let original = reference(&store, &b);
    let target = reference(&store, &copy);
    let (_, continuation) = store.activate(&owner, &d.id, &copy.id).unwrap();
    continuation.acknowledge("reviewed".into()).await.unwrap();
    start_turn(&continuation, &owner, 2).await;
    finish_turn(&continuation, &owner, 2).await;
    assert!(fact(&store, &owner, &original, &original, 1).is_ok());
    unavailable(fact(&store, &owner, &original, &target, 1));
    assert!(
        !fact(&store, &owner, &original, &target, 2)
            .unwrap()
            .inherited
    );
    // Reuse an imported ordinal as a native admission after allocator damage.
    // UNIQUE(session_id,turn_id) still holds: only the second fact has a run.
    store
        .connection()
        .unwrap()
        .execute("UPDATE sessions SET next_turn=1 WHERE id=?1", [&d.id])
        .unwrap();
    start_turn(&continuation, &owner, 1).await;
    finish_turn(&continuation, &owner, 1).await;
    unavailable(fact(&store, &owner, &original, &target, 1));
}

#[tokio::test]
async fn committed_turn_fact_rejects_an_unsealed_link_to_real_sibling_work() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let (s, b) = store.create(&owner, "source", binding()).unwrap();
    let (_, j) = store.activate(&owner, &s.id, &b.id).unwrap();
    start_turn(&j, &owner, 1).await;
    finish_turn(&j, &owner, 1).await;
    let legacy = store
        .fork(&owner, &s.id, "not Turn 2", &j.branch().unwrap().head)
        .unwrap();
    start_turn(&j, &owner, 2).await;
    finish_turn(&j, &owner, 2).await;
    let other = j.branch().unwrap().head;
    let (_, ext) = store.activate(&owner, &s.id, &legacy.id).unwrap();
    start_turn(&ext, &owner, 3).await;
    finish_turn(&ext, &owner, 3).await;
    let (d, fork) = store
        .create_agent_from_agent_history(
            &owner,
            &s.id,
            &legacy.id,
            "sealed",
            binding(),
            AgentHistoryForkAccess::Private,
        )
        .unwrap();
    let dest = reference(&store, &fork);
    unavailable(fact(&store, &owner, &dest, &dest, 2));
    assert!(fact(&store, &owner, &dest, &dest, 3).is_ok());
    let span:String = store.connection().unwrap().query_row("SELECT b.local_span_id FROM history_bases b
        JOIN agent_state_current a ON a.history_base_id=b.base_id WHERE a.session_id=?1 AND a.branch_id=?2",
        params![d.id, fork.id],|r|r.get(0)).unwrap();
    {
        let c = store.connection().unwrap();
        let mut too_small = 1;
        assert!(matches!(
            span_turn_member(&c, &span, 1, &mut too_small),
            Err(Error::Limit(_))
        ));
        let digest = raw_node_digest(&c, &s.id, &other).unwrap();
        // Even the genuine backing node, genuine digest, correct ordinal range
        // and a real original run do not authorize a post-seal membership link.
        c.execute(
            "INSERT INTO history_span_nodes SELECT ?1,MAX(ordinal)+1,?2,?3 FROM history_span_nodes
            WHERE span_id=?1",
            params![span, other, digest],
        )
        .unwrap();
    }
    unavailable(fact(&store, &owner, &dest, &dest, 2));
    assert!(children_origin(&store, &owner, &fork, 2).is_err());
    unavailable(fact(&store, &owner, &dest, &dest, 3));
}
