//! Drive ordinary Event subscriptions through a live recipient's original bounded
//! wake grant. The Store owns scan progress, accepted Inputs and deduplication.

use super::*;
use aw_store::{EventSubscriptionState, EventSubscriptionView};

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

    /// Recheck this driver's durable rules after commits by another Store process.
    pub(crate) fn reconcile_recipient_events(&self, agent: &str) -> Result<()> {
        if let Some(live) = self.live_owner_optional(agent)? {
            if live.wake.is_some() {
                self.reconcile_model_event_subscriptions(agent, &live, true)?;
            }
        }
        Ok(())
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
            if self
                .live_owner_optional(&rule.recipient_ref)?
                .is_none_or(|current| !Arc::ptr_eq(&current.registration, &live.registration))
            {
                return Err(Error::Conflict("Event recipient driver changed"));
            }
            self.revalidate_wake_admission(&recipient, Some(&actor))
                .map(drop)
        };
        let mut after = 0;
        loop {
            verify()?;
            let more = rule.state == EventSubscriptionState::Active
                && self.store.deliver_event_wake(rule, 32)?.more;
            // Recovery also visits previously accepted Inputs whose signal was
            // lost. The original ActorQueue uses the durable EventInput ID.
            loop {
                let (inputs, next) = self.store.pending_event_wakes(&actor, rule, after, 32)?;
                for input in &inputs {
                    verify()?;
                    let (view, _) = live.owner.admit_ready_event_input(input)?;
                    if signal && view.state == aw_store::QueueState::Pending {
                        if let Some(wake) = &live.wake {
                            wake.wake()?;
                        }
                    }
                }
                match next {
                    Some(position) => after = position,
                    None => break,
                }
            }
            if !more {
                return Ok(());
            }
        }
    }
}
