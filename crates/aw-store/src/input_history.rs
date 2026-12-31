//! Private host attribution. Native Run + trace position, never prompt matching.
use crate::{
    agent_owner::{self, AgentKey, AgentPermission},
    context, db, decode, history_owner, idle_agent_branch_in, json, session_in, BranchInfo,
};
use aw_agent_core::{
    input_history::{Origin, RestoredInputs, Source},
    Error, HistoryState, PrincipalId, Result, Role,
};
use rusqlite::{params, Connection, OptionalExtension};

fn decode_source(origin: &str, tags: &str) -> Result<Source> {
    let origin = match origin {
        "unknown" => Origin::Unknown,
        "human" => Origin::Human,
        "automation" => Origin::Automation,
        "agent" => Origin::Agent,
        _ => return Err(Error::Storage("invalid stored input origin")),
    };
    Source::new(origin)
        .with_tags(decode::<Vec<String>>(tags)?)
        .map_err(|_| Error::Storage("invalid stored input tags"))
}

fn optional_source(c: &Connection, sql: &str, params: impl rusqlite::Params) -> Result<Source> {
    let stored: Option<(String, String)> = db(c
        .query_row(sql, params, |row| Ok((row.get(0)?, row.get(1)?)))
        .optional())?;
    match stored {
        Some((origin, tags)) => decode_source(&origin, &tags),
        None => Ok(Source::default()),
    }
}

/// A move preserves the write-once payload; editing it severs the attribution.
pub(crate) fn queued_in(c: &Connection, fact: &crate::ActorQueueFact) -> Result<Source> {
    let request = &fact.request;
    optional_source(
        c,
        "SELECT f.origin,f.tags_json FROM self_followups f
         JOIN agent_input_mutation_replay m ON m.actor_user_id=f.actor_user_id AND m.request_id=f.send_id
         WHERE f.queue_id=?1 AND f.payload_ref=?2 AND m.session_id=?3 AND m.branch_id=?4
           AND m.operation='send' AND m.state='applied'",
        params![
            request.request_id,
            fact.payload_ref,
            request.session_id,
            request.branch_id
        ],
    )
}

/// After retry authorization, inherit only attempt one's opening. No row means
/// Unknown, even if a later attempt or the retry caller supplies labels.
pub(crate) fn copy_retry_opening_in(c: &Connection, run: &str) -> Result<Source> {
    optional_source(
        c,
        "INSERT INTO run_input_attribution(run_id,message_index,origin,tags_json)
         SELECT retry.id,0,i.origin,i.tags_json
         FROM runs retry
         JOIN llm_attempts a ON a.operation_id=retry.operation_id AND a.attempt_no=1
         JOIN runs r ON r.id=a.run_id AND r.operation_id=a.operation_id
             AND r.attempt_no=a.attempt_no AND r.session_id=retry.session_id
         JOIN run_input_attribution i ON i.run_id=r.id AND i.message_index=0
         WHERE retry.id=?1 AND retry.attempt_no>1
         RETURNING origin,tags_json",
        [run],
    )
}

pub(crate) fn record_in(
    c: &Connection,
    run: &str,
    index: usize,
    source: &Source,
    actor: Option<&PrincipalId>,
) -> Result<()> {
    if source.origin() == Origin::Unknown && source.tags().is_empty() && actor.is_none() {
        return Ok(());
    }
    db(c.execute(
        "INSERT INTO run_input_attribution(run_id,message_index,origin,tags_json,actor)
         VALUES(?1,?2,?3,?4,?5)",
        params![
            run,
            index,
            source.origin().as_str(),
            json(&source.tags())?,
            actor.map(PrincipalId::as_str)
        ],
    ))?;
    Ok(())
}

/// Read attribution only after checking the exact idle projection. An Agent
/// load supplies its own history; a private owner read uses the saved one.
pub(crate) fn read_in(
    c: &Connection,
    actor: &PrincipalId,
    expected: &BranchInfo,
    supplied: Option<&HistoryState>,
) -> Result<(HistoryState, RestoredInputs)> {
    let branch = idle_agent_branch_in(c, actor, &expected.session_id, &expected.id)?;
    if branch.head != expected.head || branch.revision != expected.revision {
        return Err(Error::Conflict("Agent input history changed"));
    }
    let session = if supplied.is_some() {
        context::authorize_node(c, &branch.session_id, &branch.head, actor)?;
        session_in(c, &branch.session_id)?
    } else {
        let record = context::authorized_session_record(c, &branch.session_id, actor)?;
        if record.owner != *actor {
            return Err(Error::Denied("prompt history requires the Session owner"));
        }
        history_owner::source::require_private_audience(
            c,
            &branch.session_id,
            &crate::session_owner_user(c, &branch.session_id)?,
        )?;
        record.into_info(c, &branch.session_id)?
    };
    let mut nodes = Vec::with_capacity(supplied.map_or(0, |h| h.turns.len()));
    let history = history_owner::effective_history(c, &session, &branch, |_, segment| {
        nodes.extend(
            segment
                .iter()
                .filter(|n| n.kind == "turn")
                .map(|n| n.id.clone()),
        );
        Ok(())
    })?;
    if let Some(supplied) = supplied {
        // Local Turn IDs alone are not proof of identical ordered inputs.
        if history.turns.len() != supplied.turns.len()
            || !history
                .turns
                .iter()
                .zip(&supplied.turns)
                .all(|(a, b)| a.same_inputs(b))
        {
            return Err(Error::Conflict("Agent input projection changed"));
        }
    } else {
        crate::Conversation::validate_history(&session.binding.system_prompt, &history)?;
    }
    let mut inputs = RestoredInputs::default();
    // Follow only verified effective nodes, including exact inherited spans.
    // The backing Session + Turn ID seeks one native Run; imports have none.
    let destination = AgentKey::new(&branch.session_id, &branch.id);
    let mut runs = db(c.prepare_cached(
        "SELECT r.id,r.session_id,r.branch_id
         FROM nodes n JOIN runs r ON r.session_id=n.session_id AND r.turn_id=?2
             AND r.final_node=n.id AND r.prompt_node=n.parent_id
         WHERE n.id=?1 AND r.status<>'running'
           AND EXISTS(SELECT 1 FROM run_input_attribution a WHERE a.run_id=r.id)",
    ))?;
    let mut query = db(c.prepare_cached(
        "SELECT message_index,origin,tags_json,actor FROM run_input_attribution WHERE run_id=?1",
    ))?;
    for (node, turn) in nodes.iter().zip(&history.turns) {
        let run: Option<(String, String, String)> = db(runs
            .query_row(params![node, turn.id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional())?;
        let Some((run, session, origin)) = run else {
            continue;
        };
        // Neither a shared Session nor a seal grants the executing Agent's labels.
        let original = AgentKey::new(&session, &origin);
        if original != destination {
            match agent_owner::authorize_permission(c, actor, original, AgentPermission::View)
                .and_then(|_| context::authorize_node(c, &session, node, actor))
            {
                Ok(()) => {}
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(_) => continue,
            }
        }
        let mut rows = db(query.query([run]))?;
        while let Some(row) = db(rows.next())? {
            let index: usize = db(row.get(0))?;
            let source =
                decode_source(&db(row.get::<_, String>(1))?, &db(row.get::<_, String>(2))?)?;
            let actor = db(row.get::<_, Option<String>>(3))?
                .map(PrincipalId::new)
                .transpose()
                .map_err(|_| Error::Storage("invalid stored input actor"))?;
            if index != 0
                && turn
                    .context_messages
                    .get(index)
                    .is_none_or(|m| m.role != Role::User)
            {
                return Err(Error::Storage("input attribution is not on a User message"));
            }
            inputs.record(turn.id, index, source, actor);
        }
    }
    Ok((history, inputs))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        harness_binding::tests::{create, PrivateTemp},
        SessionStore,
    };
    use aw_agent_core::{
        input_history::View, Agent, AgentOptions, ModelCall, ModelFuture, ModelOutput, ModelReply,
        Provider, TurnJournal, TurnStart,
    };
    use std::{future::pending, sync::Arc};

    struct Echo;
    impl Provider for Echo {
        fn invoke<'a>(&'a self, _: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            Box::pin(async move {
                out.text("answer")?;
                Ok(ModelReply::answer(Default::default()))
            })
        }
    }

    pub(crate) fn new_agent() -> Result<Agent> {
        Agent::builder(Arc::new(Echo), AgentOptions::new("fixture", "model")).build()
    }

    #[tokio::test]
    async fn private_inputs_follow_only_exact_history_after_reopen() -> Result<()> {
        let temp = PrivateTemp::new();
        let mut agent = new_agent()?;
        let actor = agent.actor().clone();
        let store = SessionStore::open(&temp.0)?;
        let (session, main, _) = create(&store, &actor, &temp.0);
        let (view, handle) = store.activate(&actor, &session.id, &main.id)?;
        agent.load_history(view.history, Some(Arc::new(handle.clone())))?;
        let selected = agent.default_selection()?;
        let human = Source::new(Origin::Human);
        agent
            .generate_from(
                human,
                aw_agent_core::Generate::text("same").using(&selected),
                pending(),
                |_| {},
            )
            .await?;
        let fork = store.fork(&actor, &session.id, "prefix", &handle.branch()?.head)?;
        let plugin = Source::new(Origin::Automation).with_tags(["private:test".into()])?;
        agent
            .generate_from(
                plugin,
                aw_agent_core::Generate::text("same").using(&selected),
                pending(),
                |_| {},
            )
            .await?;
        let export = store.export_jsonl(&actor, &session.id)?;
        assert!(!String::from_utf8_lossy(&export).contains("private:test"));
        // A busy handle cannot disclose labels for the previous projection.
        // Recovery retains the admitted opening even without a final trace.
        let interrupted = agent.next_turn_id();
        let original = Source::new(Origin::Agent).with_tags(["private:original".into()])?;
        let start = TurnStart {
            turn_id: interrupted,
            prompt: "interrupted".into(),
            identity: agent.default_identity()?,
        };
        handle
            .begin(aw_agent_core::TurnAdmission::from(start).with_source(original.clone()))
            .await?;
        agent.load_history(agent.history_state(), Some(Arc::new(handle)))?;
        assert_eq!(
            agent
                .input_history()
                .select(agent.turns(), View::UserMessages)
                .count(),
            0
        );
        drop((agent, store));

        let store = SessionStore::open(&temp.0)?;
        let mut resumed = new_agent()?;
        let (main_view, handle) = store.activate(&actor, &session.id, &main.id)?;
        resumed.load_history(main_view.history.clone(), Some(Arc::new(handle)))?;
        let tagged = |agent: &Agent| {
            agent
                .input_history()
                .select(agent.turns(), View::Tag("private:test"))
                .map(|input| input.turn.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(tagged(&resumed), [2]);
        assert_eq!(
            resumed
                .input_history()
                .recall(resumed.turns(), View::Origin(Origin::Agent), 1),
            ["interrupted"]
        );
        let (view, fork_handle) = store.activate(&actor, &session.id, &fork.id)?;
        resumed.load_history(view.history, Some(Arc::new(fork_handle.clone())))?;
        assert!(tagged(&resumed).is_empty());
        assert_eq!(
            resumed
                .input_history()
                .recall(resumed.turns(), View::UserTurns, 1),
            ["same"]
        );
        let mut altered = resumed.history_state();
        altered.turns[0].context_messages[0].id += 1;
        resumed.load_history(altered, Some(Arc::new(fork_handle.clone())))?;
        assert!(resumed
            .input_history()
            .select(resumed.turns(), View::UserMessages)
            .next()
            .is_none());
        resumed.load_history(main_view.history, Some(Arc::new(fork_handle)))?;
        assert!(tagged(&resumed).is_empty());
        assert_eq!(
            resumed
                .input_history()
                .select(resumed.turns(), View::Origin(Origin::Unknown))
                .count(),
            3
        );

        // A retry fork has no copy of the interrupted Turn in its live prefix.
        let offer = store
            .interactive_retry_for_turn(&actor, &session.id, interrupted)?
            .expect("interactive retry");
        store.authorize_retry(&actor, &offer.id)?;
        let retry = store.fork(&actor, &session.id, "retry", &offer.origin_head)?;
        let (view, handle) = store.activate(&actor, &session.id, &retry.id)?;
        let handle = Arc::new(handle);
        resumed.load_history(view.history, Some(handle.clone()))?;
        let _binding = handle.bind_retry_operation_scoped(offer.id)?;
        let caller = Source::new(Origin::Human).with_tags(["private:caller".into()])?;
        let selected = resumed.default_selection()?;
        let turn = resumed
            .generate_from(
                caller,
                aw_agent_core::Generate::text(&offer.prompt).using(&selected),
                pending(),
                |_| {},
            )
            .await?
            .into_turn();
        let check_retry = |agent: &Agent| {
            let input = agent
                .input_history()
                .select(agent.turns(), View::All)
                .next_back()
                .unwrap();
            assert_eq!(input.turn.id, turn.id);
            assert_eq!(input.source.origin(), original.origin());
            assert_eq!(input.source.tags(), original.tags());
        };
        check_retry(&resumed);
        resumed.load_history(resumed.history_state(), Some(handle.clone()))?;
        check_retry(&resumed);
        handle.read_owned_input_history()?;
        store.grant(
            &actor,
            &session.id,
            &PrincipalId::new("guest")?,
            Some(false),
        )?;
        assert!(matches!(
            handle.read_owned_input_history(),
            Err(Error::Denied(_))
        ));
        Ok(())
    }
}
