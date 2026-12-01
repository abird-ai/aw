//! Direct work children of the current or host-routed Agent, not its Turn timeline.

use super::{
    agent_edges::{direct_agent_child_generation, direct_agent_children, MAX_RELATIONS},
    check_cancelled, db, exact_view_binding,
    turn_page::finite_publications,
    AgentBindingInfo, AgentExecutionBinding, CancellationToken, Digest, Error, JobListRequest,
    JobRootPager, PrincipalId, Result, SessionStore, Sha256, StoreScope,
};
use aw_tools::{
    filesystem::job_manager::MAX_JOB_LIST_PAGE,
    jobs_list::{AgentChildLifecycle, AgentChildStatus, AgentChildrenPage},
};
use rusqlite::Transaction;
use std::cmp::Reverse;

/// A route changes the parent of the query, never the execution caller or viewer.
pub(super) struct ChildrenAuthority<'a> {
    pub caller: &'a AgentExecutionBinding,
    pub foreign: Option<(&'a AgentExecutionBinding, [u8; 32], u64)>,
    pub caller_writer: Option<u64>,
}

impl JobRootPager {
    fn agent_view_anchor(
        &self,
        tx: &Transaction<'_>,
        viewer: &PrincipalId,
        authority: &ChildrenAuthority<'_>,
        grant: [u8; 32],
    ) -> Result<(AgentBindingInfo, [u8; 32])> {
        if grant == [0; 32] {
            return Err(Error::Denied(
                "missing Agent children authority fingerprint",
            ));
        }
        let domain: &[u8] = match authority.foreign {
            Some((_, route, _)) if route == [0; 32] => {
                return Err(Error::Denied("missing Agent children route incarnation"));
            }
            Some((target, _, _)) if target == authority.caller => {
                return Err(Error::Denied(
                    "routed Agent children require a foreign target",
                ));
            }
            Some(_) => b"aw-routed-agent-children-v1\0",
            None => b"aw-agent-children-v1\0",
        };
        let (caller, access_generation) = exact_view_binding(tx, viewer, authority.caller)?;
        let mut hash = self.caller_scope(domain, &StoreScope::load(tx)?, viewer, &caller, grant);
        // A replacement pager must not reproduce a page proof, even if its
        // caller reused the same finite exposure generation label.
        hash.update(self.instance);
        hash.update(access_generation);
        let parent = if let Some((target, route, writer_epoch)) = authority.foreign {
            let (parent, target_generation) = exact_view_binding(tx, viewer, target)?;
            // The writer can transfer after the host verifies the live route.
            crate::workspace_writer::verify_writer_epoch_for_session(
                tx,
                target.session_id(),
                writer_epoch,
            )?;
            hash.update(route);
            hash.update(writer_epoch.to_be_bytes());
            for part in [
                target.session_id(),
                target.branch_id(),
                target.canonical_ref(),
            ] {
                hash.update((part.len() as u64).to_be_bytes());
                hash.update(part.as_bytes());
            }
            hash.update(target_generation);
            parent
        } else {
            caller
        };
        Ok((parent, hash.finalize().into()))
    }

    fn direct_children_anchor(
        &self,
        tx: &Transaction<'_>,
        viewer: &PrincipalId,
        authority: ChildrenAuthority<'_>,
        grant: [u8; 32],
        cancel: &CancellationToken,
    ) -> Result<(AgentBindingInfo, [u8; 32])> {
        if authority.caller_writer.is_none() {
            return self.agent_view_anchor(tx, viewer, &authority, grant);
        }
        let (binding, hash) = self.children_authority_anchor(
            tx,
            viewer,
            authority,
            grant,
            b"aw-admitted-agent-children-v1\0",
            cancel,
        )?;
        Ok((binding, hash.finalize().into()))
    }

    pub(super) fn children_authority_anchor(
        &self,
        tx: &Transaction<'_>,
        viewer: &PrincipalId,
        authority: ChildrenAuthority<'_>,
        grant: [u8; 32],
        domain: &[u8],
        cancel: &CancellationToken,
    ) -> Result<(AgentBindingInfo, Sha256)> {
        let (binding, anchor) = self.agent_view_anchor(tx, viewer, &authority, grant)?;
        check_cancelled(cancel, None)?;
        let mut hash = Sha256::new();
        hash.update(domain);
        hash.update(anchor);
        hash.update([u8::from(authority.caller_writer.is_some())]);
        if let Some(epoch) = authority.caller_writer {
            crate::workspace_writer::verify_writer_epoch_for_session(
                tx,
                authority.caller.session_id(),
                epoch,
            )?;
            check_cancelled(cancel, None)?;
            hash.update(epoch.to_be_bytes());
        }
        Ok((binding, hash))
    }

    /// Bind one finite Job's original publication on the routed target to the
    /// caller's current route and both Views. Actor calls also bind the caller's
    /// admitted writer epoch; trusted direct listings pass `None`. Does not enumerate children.
    #[allow(clippy::too_many_arguments)]
    pub fn routed_finite_children_scope(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        target: &AgentExecutionBinding,
        route: [u8; 32],
        writer_epoch: u64,
        canonical_ref: &str,
        initiating_actor: &str,
        grant: [u8; 32],
        caller_writer_epoch: Option<u64>,
        cancel: &CancellationToken,
    ) -> Result<[u8; 32]> {
        check_cancelled(cancel, None)?;
        let mut connection = store.connection()?;
        check_cancelled(cancel, None)?;
        let tx = db(connection.transaction())?;
        let (binding, mut hash) = self.children_authority_anchor(
            &tx,
            viewer,
            ChildrenAuthority {
                caller,
                foreign: Some((target, route, writer_epoch)),
                caller_writer: caller_writer_epoch,
            },
            grant,
            b"aw-routed-finite-children-v1\0",
            cancel,
        )?;
        self.bind_original_publication(&tx, &mut hash, &binding, canonical_ref, initiating_actor)?;
        db(tx.commit())?;
        check_cancelled(cancel, None)?;
        Ok(hash.finalize().into())
    }

    /// Recheck the anchor, ordered Agent rows, and (last) any lookahead Agent.
    /// This is a disclosure proof, not a cursor or a grant to the children.
    pub fn agent_children_scope(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        owner: &AgentExecutionBinding,
        grant: [u8; 32],
        agents: &[&str],
    ) -> Result<[u8; 32]> {
        self.agent_children_scope_cancellable(
            store,
            viewer,
            owner,
            grant,
            agents,
            &CancellationToken::new(),
        )
    }

    pub fn agent_children_scope_cancellable(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        owner: &AgentExecutionBinding,
        grant: [u8; 32],
        agents: &[&str],
        cancel: &CancellationToken,
    ) -> Result<[u8; 32]> {
        self.observed_agent_children_scope(store, viewer, owner, None, None, grant, agents, cancel)
    }

    /// Recheck both exact Views and the target's disclosed children (including
    /// lookahead). The host supplies the verified route incarnation and target writer epoch.
    #[allow(clippy::too_many_arguments)]
    pub fn routed_agent_children_scope(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        target: &AgentExecutionBinding,
        route: [u8; 32],
        writer_epoch: u64,
        grant: [u8; 32],
        agents: &[&str],
        cancel: &CancellationToken,
    ) -> Result<[u8; 32]> {
        self.observed_agent_children_scope(
            store,
            viewer,
            caller,
            Some((target, route, writer_epoch)),
            None,
            grant,
            agents,
            cancel,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn observed_agent_children_scope(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        foreign: Option<(&AgentExecutionBinding, [u8; 32], u64)>,
        caller_writer: Option<u64>,
        grant: [u8; 32],
        agents: &[&str],
        cancel: &CancellationToken,
    ) -> Result<[u8; 32]> {
        check_cancelled(cancel, None)?;
        if agents.len() > MAX_JOB_LIST_PAGE + 1
            || agents
                .iter()
                .any(|r| r.len() > aw_tools::execution_ref::MAX_REF_BYTES)
        {
            return Err(Error::Limit("invalid Agent children proof size"));
        }
        let mut connection = store.connection()?;
        check_cancelled(cancel, None)?;
        let tx = db(connection.transaction())?;
        let (binding, anchor) = self.direct_children_anchor(
            &tx,
            viewer,
            ChildrenAuthority {
                caller,
                foreign,
                caller_writer,
            },
            grant,
            cancel,
        )?;
        let mut hash = page_proof(anchor);
        for reference in agents {
            check_cancelled(cancel, None)?;
            let generation = direct_agent_child_generation(&tx, viewer, &binding, reference)?;
            bind_agent(&mut hash, reference, generation);
        }
        db(tx.commit())?;
        check_cancelled(cancel, None)?;
        Ok(hash.finalize().into())
    }

    pub fn agent_children_page(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        owner: &AgentExecutionBinding,
        request: JobListRequest,
    ) -> Result<AgentChildrenPage> {
        self.agent_children_page_cancellable(
            store,
            viewer,
            owner,
            request,
            &CancellationToken::new(),
            None,
        )
    }

    pub fn agent_children_page_cancellable(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        owner: &AgentExecutionBinding,
        request: JobListRequest,
        cancel: &CancellationToken,
        causal: Option<&CancellationToken>,
    ) -> Result<AgentChildrenPage> {
        self.observed_agent_children_page(store, viewer, owner, None, None, request, cancel, causal)
    }

    /// List the routed target's direct work under the viewer's own authority.
    /// A host route incarnation scopes navigation; it does not confer View.
    #[allow(clippy::too_many_arguments)]
    pub fn routed_agent_children_page(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        target: &AgentExecutionBinding,
        route: [u8; 32],
        writer_epoch: u64,
        request: JobListRequest,
        cancel: &CancellationToken,
        causal: Option<&CancellationToken>,
    ) -> Result<AgentChildrenPage> {
        self.observed_agent_children_page(
            store,
            viewer,
            caller,
            Some((target, route, writer_epoch)),
            None,
            request,
            cancel,
            causal,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn observed_agent_children_page(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        foreign: Option<(&AgentExecutionBinding, [u8; 32], u64)>,
        caller_writer: Option<u64>,
        request: JobListRequest,
        cancel: &CancellationToken,
        causal: Option<&CancellationToken>,
    ) -> Result<AgentChildrenPage> {
        check_cancelled(cancel, causal)?;
        if !(1..=MAX_JOB_LIST_PAGE).contains(&request.limit) {
            return Err(Error::Denied("invalid Agent children page limit"));
        }
        let mut connection = store.connection()?;
        check_cancelled(cancel, causal)?;
        let tx = db(connection.transaction())?;
        let (binding, anchor) = self.direct_children_anchor(
            &tx,
            viewer,
            ChildrenAuthority {
                caller,
                foreign,
                caller_writer,
            },
            request.authority_fingerprint,
            cancel,
        )?;
        let (through, ceiling) = self.child_range(&tx, request.cursor.as_deref(), &anchor)?;
        let take = request.limit + 1;
        let agents = direct_agent_children(
            &tx,
            viewer,
            &binding,
            through,
            ceiling,
            take,
            cancel,
            causal,
            &mut { MAX_RELATIONS },
        )?;
        check_cancelled(cancel, causal)?;
        // Agent ownership comes from both original exposure facts, not the
        // active Turn or history membership. Inherited history publishes no Job.
        let jobs = finite_publications(
            &tx,
            &binding,
            self.generation(),
            None,
            ceiling,
            take,
            || check_cancelled(cancel, causal),
        )?;
        let mut merged: Vec<_> = agents
            .into_iter()
            .map(|r| (r, true))
            .chain(jobs.into_iter().map(|r| (r, false)))
            .collect();
        // Each original creation/publication has its own Store commit position.
        merged.sort_unstable_by_key(|(row, _)| Reverse(row.position));
        let mut hash = page_proof(anchor);
        let mut statuses = Vec::new();
        let mut lookahead_agent = None;
        let mut lookahead_finite = None;
        let mut rows = Vec::with_capacity(merged.len().min(take));
        for (index, (row, agent)) in merged.into_iter().take(take).enumerate() {
            check_cancelled(cancel, causal)?;
            if agent {
                let reference = &row.canonical_ref;
                let generation = if index == request.limit {
                    // The existence of a next row is itself a disclosure.
                    lookahead_agent = Some(reference.clone());
                    direct_agent_child_generation(&tx, viewer, &binding, reference)?
                } else {
                    // Exact edge and View proven in this same transaction. Take
                    // only the compact status from the original Agent owner.
                    let (status, generation) = child_status(&tx, viewer, reference)?;
                    statuses.push(status);
                    generation
                };
                bind_agent(&mut hash, reference, generation);
            } else if index == request.limit {
                // The host must verify this publication before disclosing a continuation.
                lookahead_finite = Some(row.canonical_ref.clone());
            }
            rows.push(row);
        }
        db(tx.commit())?;
        drop(connection);
        let page = self.seal_page(&anchor, through, rows, request.limit)?;
        check_cancelled(cancel, causal)?;
        Ok(AgentChildrenPage {
            page,
            statuses,
            lookahead_agent,
            lookahead_finite,
            proof: hash.finalize().into(),
        })
    }
}

pub(super) fn child_status(
    tx: &Transaction<'_>,
    viewer: &PrincipalId,
    reference: &str,
) -> Result<(AgentChildStatus, [u8; 32])> {
    let (lifecycle, revision, generation) =
        crate::agent_host::list_status_in(tx, viewer, reference)?;
    Ok((
        AgentChildStatus {
            canonical_ref: reference.to_owned(),
            revision,
            lifecycle: match lifecycle {
                crate::AgentLifecycle::Open => AgentChildLifecycle::Open,
                crate::AgentLifecycle::Closing => AgentChildLifecycle::Closing,
                crate::AgentLifecycle::Closed => AgentChildLifecycle::Closed,
            },
        },
        generation,
    ))
}

fn page_proof(anchor: [u8; 32]) -> Sha256 {
    let mut hash = Sha256::new();
    hash.update(b"aw-agent-children-page-proof-v1\0");
    hash.update(anchor);
    hash
}

fn bind_agent(hash: &mut Sha256, reference: &str, generation: [u8; 32]) {
    hash.update((reference.len() as u64).to_be_bytes());
    hash.update(reference.as_bytes());
    hash.update(generation);
}
