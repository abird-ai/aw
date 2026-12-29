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
        _agent: &str,
        binding: &AgentBindingInfo,
    ) -> Result<()> {
        self.notify_event_subscribers();
        self.publish_revision(binding)
    }

    /// Recheck this driver's durable rules and accepted Inputs after foreign commits.
    pub(crate) fn reconcile_recipient_events(&self, agent: &str) -> Result<()> {
        let Some(live) = self
            .live_owner_optional(agent)?
            .filter(|live| live.wake.is_some())
        else {
            return Ok(());
        };
        self.reconcile_model_event_subscriptions(agent, &live, true)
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
