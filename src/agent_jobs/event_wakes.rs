//! Drive ordinary Event subscriptions through a live recipient's original bounded
//! wake grant. The Store owns scan progress, accepted Inputs and deduplication.

use super::*;
use aw_store::EventSubscriptionView;

impl Router {
    /// Triggered by an original source commit. A blocked/offline recipient cannot
    /// undo a publication. Its generation and accepted Inputs survive reconnect.
    pub(crate) fn notify_event_subscribers(&self) {
        let owners = match self.owners.lock() {
            Ok(owners) => owners
                .iter()
                .filter(|(_, live)| live.wake.is_some())
                .map(|(agent, live)| (agent.clone(), live.clone()))
                .collect::<Vec<_>>(),
            Err(_) => return,
        };
        for (agent, live) in owners {
            let _ = self.reconcile_model_event_subscriptions(&agent, &live, true);
        }
    }

    /// Project accepted Inputs after a source commit, including ones left
    /// between durable admission and ActorQueue projection by a prior owner.
    pub(super) fn reconcile_source_events(
        &self,
        agent: &str,
        binding: &AgentBindingInfo,
    ) -> Result<()> {
        let recover = |recipient: &str| {
            if let Some(live) = self.live_owner_optional(recipient)? {
                self.project_translated_inputs(recipient, &live, true)?;
            }
            Ok(())
        };
        let mut first_error = recover(agent).err();
        self.notify_event_subscribers();

        let targets = self.store.translated_event_wake_rules_for_agent(
            &binding.session_id,
            &binding.branch_id,
            4096,
        )?;
        // Rules are ordered by recipient. Recover once per owner even if
        // another rule changed during catch-up.
        for rules in targets.chunk_by(|a, b| a.recipient_ref == b.recipient_ref) {
            for rule in rules {
                if let Err(error) = self.store.catch_up_translated_event_wake(rule, 16) {
                    first_error.get_or_insert(error);
                }
            }
            if let Err(error) = recover(&rules[0].recipient_ref) {
                first_error.get_or_insert(error);
            }
        }
        self.publish_revision(binding)?;
        first_error.map_or(Ok(()), Err)
    }

    pub(super) fn project_translated_inputs(
        &self,
        agent: &str,
        live: &LiveOwner,
        signal: bool,
    ) -> Result<()> {
        let (owner, _, _, _, writer_epoch) = live.owner.bound_peer_scope();
        let inputs = self
            .store
            .pending_translated_event_wakes(owner, agent, writer_epoch)?;
        let mut pending = 0usize;
        for input in &inputs {
            self.require_event_recipient(agent, live)?;
            match live.owner.admit_ready_event_input(input) {
                Ok((view, _)) if view.state == aw_store::QueueState::Pending => {
                    pending += 1;
                }
                Ok(_) => {}
                Err(Error::Limit(_)) => break,
                Err(error) => return Err(error),
            }
        }
        if signal && pending != 0 {
            if let Some(wake) = live.wake.as_ref() {
                self.require_event_recipient(agent, live)?;
                for _ in 0..pending {
                    wake.wake()?;
                }
            }
        }
        Ok(())
    }

    /// Recheck this driver's durable rules and accepted Inputs after foreign commits.
    pub(crate) fn reconcile_recipient_events(&self, agent: &str) -> Result<()> {
        let Some(live) = self
            .live_owner_optional(agent)?
            .filter(|live| live.wake.is_some())
        else {
            return Ok(());
        };
        let native = self.reconcile_model_event_subscriptions(agent, &live, true);
        // A routed scan can also accept a translated Input, but its native
        // readiness pass never projects it. Recover that custody even if
        // another subscription failed. Never scan a legacy book here.
        native.and(self.project_translated_inputs(agent, &live, true))
    }

    pub(super) fn reconcile_model_event_subscriptions(
        &self,
        agent: &str,
        live: &LiveOwner,
        signal: bool,
    ) -> Result<()> {
        let mut after: Option<(String, u64)> = None;
        let mut first_error = None;
        loop {
            let page = self.store.event_wake_rules(
                &self.actor,
                agent,
                after.as_ref().map(|(s, g)| (s.as_str(), *g)),
                32,
            )?;
            for rule in &page {
                if rule.authority_ref.starts_with("jwa_") {
                    // Every recipient and generation has independent delivery custody.
                    let resume = signal
                        || self.store.source_wake_pending(
                            &self.actor,
                            &rule.recipient_ref,
                            &rule.subject,
                            rule.generation,
                        )?;
                    if let Err(error) = self.deliver_model_event_rule(live, rule, resume) {
                        first_error.get_or_insert(error);
                    }
                }
            }
            if page.len() < 32 {
                return first_error.map_or(Ok(()), Err);
            }
            after = page.last().map(|r| (r.subject.clone(), r.generation));
        }
    }

    pub(super) fn require_event_recipient(&self, agent: &str, live: &LiveOwner) -> Result<()> {
        let owners = self.owners.lock().map_err(|_| REGISTRY_POISONED)?;
        if owners
            .get(agent)
            .is_none_or(|current| !Arc::ptr_eq(&current.registration, &live.registration))
        {
            return Err(Error::Conflict("Event recipient driver changed"));
        }
        Ok(())
    }

    fn deliver_model_event_rule(
        &self,
        live: &LiveOwner,
        rule: &EventSubscriptionView,
        signal: bool,
    ) -> Result<()> {
        let recipient = AgentWakeRecipient {
            canonical_ref: rule.recipient_ref.clone(),
            authority_ref: rule.authority_ref.clone(),
        };
        let actor = PrincipalId::new(rule.created_by.clone())?;
        let verify = || {
            self.require_event_recipient(&rule.recipient_ref, live)?;
            live.owner.verify_rpc_state()?;
            self.revalidate_wake_admission(&recipient, Some(&actor))
                .map(drop)
        };
        self.store.reconcile_event_wake(
            &actor,
            rule,
            32,
            live.owner.bound_peer_scope().4,
            verify,
            |input| {
                let (view, _) = live.owner.admit_ready_event_input(input)?;
                if signal && view.state == aw_store::QueueState::Pending {
                    if let Some(wake) = &live.wake {
                        wake.wake()?;
                    }
                }
                Ok(())
            },
        )
    }
}
