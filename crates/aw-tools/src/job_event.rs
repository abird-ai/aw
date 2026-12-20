//! Small host-neutral Job event/wake value types.
//!
//! Sources own event revisions and rule generations. These values carry no
//! authority by themselves and never identify an AW Session or Agent.

use serde::{Deserialize, Serialize};

pub const MAX_EVENT_RULES: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobEventKind {
    Result,
    Settled,
    Attention,
}

impl JobEventKind {
    pub const ALL: [Self; 3] = [Self::Result, Self::Settled, Self::Attention];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Result => "result",
            Self::Settled => "settled",
            Self::Attention => "attention",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobWakeMode {
    Auto,
    Queue,
    Steer,
    Interrupt,
}

impl JobWakeMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Queue => "queue",
            Self::Steer => "steer",
            Self::Interrupt => "interrupt",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventRule {
    pub event: JobEventKind,
    pub mode: JobWakeMode,
}

impl EventRule {
    pub const fn new(event: JobEventKind, mode: JobWakeMode) -> Self {
        Self { event, mode }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EventRuleSet(Vec<EventRule>);

impl EventRuleSet {
    pub fn new<I>(rules: I) -> Result<Self, &'static str>
    where
        I: IntoIterator<Item = EventRule>,
    {
        let mut rules = rules.into_iter().collect::<Vec<_>>();
        if rules.len() > MAX_EVENT_RULES {
            return Err("too many Job event rules");
        }
        rules.sort_by_key(|rule| rule.event);
        if rules.windows(2).any(|pair| pair[0].event == pair[1].event) {
            return Err("duplicate Job event rule");
        }
        Ok(Self(rules))
    }

    pub fn as_slice(&self) -> &[EventRule] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn is_canonical(&self) -> bool {
        self.0.len() <= MAX_EVENT_RULES
            && self.0.windows(2).all(|pair| pair[0].event < pair[1].event)
    }

    pub fn get(&self, event: JobEventKind) -> Option<JobWakeMode> {
        self.0
            .binary_search_by_key(&event, |rule| rule.event)
            .ok()
            .map(|index| self.0[index].mode)
    }
}

/// Immutable source-side event delivery identity. The receiver must revalidate
/// its own current wake/Input authority before admission.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobEventDelivery {
    pub source_ref: String,
    pub event: JobEventKind,
    pub event_rev: u64,
    pub recipient_ref: String,
    /// Opaque host-issued receiver admission identity captured when the source
    /// rule was registered. Sources do not interpret this value.
    pub recipient_authority_ref: String,
    pub subscription_generation: u64,
    pub mode: JobWakeMode,
}

fn bounded_identity(value: &str) -> bool {
    !value.is_empty() && value.len() <= 2048 && value.bytes().all(|b| (b' '..=b'~').contains(&b))
}

impl JobEventDelivery {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !bounded_identity(&self.source_ref)
            || !bounded_identity(&self.recipient_ref)
            || !bounded_identity(&self.recipient_authority_ref)
            || self.event_rev == 0
            || self.subscription_generation == 0
        {
            return Err("invalid Job event delivery identity");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubscriptionUpdate {
    pub generation: u64,
    pub changed: bool,
    pub active: bool,
}

impl core::fmt::Display for SubscriptionUpdate {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "subscription={} generation={}{}",
            if self.active { "active" } else { "cleared" },
            self.generation,
            if self.changed { "" } else { " unchanged" }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceEventSubscription {
    pub recipient_ref: String,
    pub recipient_authority_ref: String,
    pub generation: u64,
    pub rules: EventRuleSet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceEventSubscriptionRef<'a> {
    pub recipient_ref: &'a str,
    pub recipient_authority_ref: &'a str,
    pub generation: u64,
    pub rules: &'a EventRuleSet,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Subscription {
    generation: u64,
    recipient_authority_ref: String,
    rules: EventRuleSet,
}

/// Pure source-side rule/event revision state. Callers serialize this with the
/// authoritative source transition; this type performs no I/O or authorization.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceEventBook {
    next_generation: u64,
    next_event_rev: u64,
    subscriptions: std::collections::BTreeMap<String, Subscription>,
}

impl SourceEventBook {
    /// First source-local Event revision that has not yet been committed.
    pub fn next_event_revision(&self) -> Result<u64, &'static str> {
        self.next_event_rev
            .checked_add(1)
            .ok_or("Job event revision exhausted")
    }

    /// Transitional constructor used while DL-200 and the legacy Job-only
    /// delivery owner share the same source-local revision sequence.
    pub fn from_next_event_revision(next_event_revision: u64) -> Result<Self, &'static str> {
        let current = next_event_revision
            .checked_sub(1)
            .ok_or("invalid next Job event revision")?;
        Ok(Self {
            next_generation: 0,
            next_event_rev: current,
            subscriptions: std::collections::BTreeMap::new(),
        })
    }

    pub fn current_event_revision(&self) -> u64 {
        self.next_event_rev
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.subscriptions.values().any(|subscription| {
            subscription.generation == 0
                || subscription.generation > self.next_generation
                || !subscription.rules.is_canonical()
        }) {
            return Err("invalid persisted Job event source state");
        }
        for (recipient_ref, subscription) in &self.subscriptions {
            if !bounded_identity(recipient_ref)
                || !bounded_identity(&subscription.recipient_authority_ref)
            {
                return Err("invalid persisted Job event recipient");
            }
        }
        Ok(())
    }

    pub fn subscription_count(&self) -> usize {
        self.subscriptions.len()
    }

    pub fn subscription_refs(
        &self,
    ) -> impl ExactSizeIterator<Item = SourceEventSubscriptionRef<'_>> {
        self.subscriptions
            .iter()
            .map(|(recipient_ref, subscription)| SourceEventSubscriptionRef {
                recipient_ref,
                recipient_authority_ref: &subscription.recipient_authority_ref,
                generation: subscription.generation,
                rules: &subscription.rules,
            })
    }

    pub fn subscriptions(&self) -> impl ExactSizeIterator<Item = SourceEventSubscription> + '_ {
        self.subscription_refs()
            .map(|subscription| SourceEventSubscription {
                recipient_ref: subscription.recipient_ref.to_owned(),
                recipient_authority_ref: subscription.recipient_authority_ref.to_owned(),
                generation: subscription.generation,
                rules: subscription.rules.clone(),
            })
    }

    pub fn replace(
        &mut self,
        recipient_ref: &str,
        recipient_authority_ref: &str,
        rules: EventRuleSet,
    ) -> Result<SubscriptionUpdate, &'static str> {
        if !bounded_identity(recipient_ref) || !bounded_identity(recipient_authority_ref) {
            return Err("invalid Job event recipient admission");
        }
        if let Some(existing) = self.subscriptions.get(recipient_ref) {
            if existing.rules == rules
                && existing.recipient_authority_ref == recipient_authority_ref
            {
                return Ok(SubscriptionUpdate {
                    generation: existing.generation,
                    changed: false,
                    active: !rules.is_empty(),
                });
            }
        } else if rules.is_empty() {
            return Ok(SubscriptionUpdate {
                generation: self.next_generation,
                changed: false,
                active: false,
            });
        }
        self.next_generation = self
            .next_generation
            .checked_add(1)
            .ok_or("Job event subscription generation exhausted")?;
        let generation = self.next_generation;
        if rules.is_empty() {
            self.subscriptions.remove(recipient_ref);
        } else {
            self.subscriptions.insert(
                recipient_ref.to_owned(),
                Subscription {
                    generation,
                    recipient_authority_ref: recipient_authority_ref.to_owned(),
                    rules,
                },
            );
        }
        Ok(SubscriptionUpdate {
            generation,
            changed: true,
            active: self
                .subscriptions
                .get(recipient_ref)
                .is_some_and(|subscription| subscription.generation == generation),
        })
    }

    /// Remove one recipient without requiring its old opaque admission token.
    /// This is the receiver-lifecycle counterpart to source-owned replacement:
    /// closing a receiver may revoke all inbound wake rules even though those
    /// rules were originally installed by many independent sources.
    pub fn retire_recipient(
        &mut self,
        recipient_ref: &str,
    ) -> Result<SubscriptionUpdate, &'static str> {
        if !bounded_identity(recipient_ref) {
            return Err("invalid Job event recipient admission");
        }
        let Some(authority_ref) = self
            .subscriptions
            .get(recipient_ref)
            .map(|subscription| subscription.recipient_authority_ref.clone())
        else {
            return Ok(SubscriptionUpdate {
                generation: self.next_generation,
                changed: false,
                active: false,
            });
        };
        self.replace(recipient_ref, &authority_ref, EventRuleSet::default())
    }

    /// Transitional DL-200 compatibility: advance the shared source-local
    /// revision for a custom Event without manufacturing a legacy Job delivery.
    pub fn advance_revision_without_delivery(&mut self) -> Result<u64, &'static str> {
        self.next_event_rev = self
            .next_event_rev
            .checked_add(1)
            .ok_or("Job event revision exhausted")?;
        Ok(self.next_event_rev)
    }

    /// Commit one factual source checkpoint. All events in the slice share one
    /// event_rev so the receiver can coalesce result+settled when their effective
    /// modes agree.
    pub fn commit(
        &mut self,
        source_ref: &str,
        events: &[JobEventKind],
    ) -> Result<Vec<JobEventDelivery>, &'static str> {
        if events.is_empty() {
            return Ok(Vec::new());
        }
        if source_ref.is_empty()
            || source_ref.len() > 2048
            || !source_ref.is_ascii()
            || source_ref.chars().any(char::is_control)
        {
            return Err("invalid Job event source ref");
        }
        let mut canonical = events.to_vec();
        canonical.sort();
        canonical.dedup();
        let event_rev = self.advance_revision_without_delivery()?;
        let mut out = Vec::new();
        for (recipient_ref, subscription) in &self.subscriptions {
            for event in &canonical {
                if let Some(mode) = subscription.rules.get(*event) {
                    let delivery = JobEventDelivery {
                        source_ref: source_ref.to_owned(),
                        event: *event,
                        event_rev,
                        recipient_ref: recipient_ref.clone(),
                        recipient_authority_ref: subscription.recipient_authority_ref.clone(),
                        subscription_generation: subscription.generation,
                        mode,
                    };
                    delivery.validate()?;
                    out.push(delivery);
                }
            }
        }
        Ok(out)
    }

    pub fn generation_for(&self, recipient_ref: &str) -> Option<u64> {
        self.subscriptions
            .get(recipient_ref)
            .map(|subscription| subscription.generation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_rules_are_unique_bounded_and_canonical() {
        let set = EventRuleSet::new([
            EventRule::new(JobEventKind::Attention, JobWakeMode::Steer),
            EventRule::new(JobEventKind::Result, JobWakeMode::Queue),
            EventRule::new(JobEventKind::Settled, JobWakeMode::Auto),
        ])
        .unwrap();
        assert_eq!(
            set.as_slice()
                .iter()
                .map(|rule| rule.event)
                .collect::<Vec<_>>(),
            vec![
                JobEventKind::Result,
                JobEventKind::Settled,
                JobEventKind::Attention
            ]
        );
        assert!(EventRuleSet::new([
            EventRule::new(JobEventKind::Result, JobWakeMode::Queue),
            EventRule::new(JobEventKind::Result, JobWakeMode::Steer),
        ])
        .is_err());
    }

    #[test]
    fn source_event_book_round_trips_without_losing_generations_or_rules() {
        let mut book = SourceEventBook::default();
        let rules = EventRuleSet::new([
            EventRule::new(JobEventKind::Result, JobWakeMode::Queue),
            EventRule::new(JobEventKind::Settled, JobWakeMode::Queue),
        ])
        .unwrap();
        let update = book
            .replace("/d:0/i:0/p:0/a:1", "jwa_fixture", rules)
            .unwrap();
        let encoded = serde_json::to_string(&book).unwrap();
        let restored: SourceEventBook = serde_json::from_str(&encoded).unwrap();
        restored.validate().unwrap();
        assert_eq!(restored, book);
        let borrowed = restored.subscription_refs().next().unwrap();
        let owned = restored.subscriptions().next().unwrap();
        assert_eq!(borrowed.recipient_ref, owned.recipient_ref);
        assert_eq!(
            borrowed.recipient_authority_ref,
            owned.recipient_authority_ref
        );
        assert_eq!(borrowed.generation, update.generation);
        assert_eq!(borrowed.rules, &owned.rules);
        assert_eq!(
            restored.generation_for("/d:0/i:0/p:0/a:1"),
            Some(update.generation)
        );

        let mut noncanonical = serde_json::to_value(&book).unwrap();
        noncanonical["subscriptions"][borrowed.recipient_ref]["rules"]
            .as_array_mut()
            .unwrap()
            .reverse();
        let noncanonical: SourceEventBook = serde_json::from_value(noncanonical).unwrap();
        assert_eq!(
            noncanonical.validate(),
            Err("invalid persisted Job event source state")
        );
    }

    #[test]
    fn source_event_book_replacement_and_checkpoint_are_generation_fenced() {
        let mut book = SourceEventBook::default();
        let rules = EventRuleSet::new([
            EventRule::new(JobEventKind::Result, JobWakeMode::Queue),
            EventRule::new(JobEventKind::Settled, JobWakeMode::Queue),
        ])
        .unwrap();
        let first = book
            .replace(
                "/d:0/i:0/p:0/a:1",
                "jwa_fixture_generation_1",
                rules.clone(),
            )
            .unwrap();
        assert!(first.changed);
        assert_eq!(
            book.replace("/d:0/i:0/p:0/a:1", "jwa_fixture_generation_1", rules,)
                .unwrap()
                .generation,
            first.generation
        );
        let deliveries = book
            .commit(
                "/d:0/i:0/p:0/a:0/t:1/j:job",
                &[JobEventKind::Settled, JobEventKind::Result],
            )
            .unwrap();
        assert_eq!(deliveries.len(), 2);
        assert_eq!(deliveries[0].event_rev, deliveries[1].event_rev);
        assert_eq!(deliveries[0].subscription_generation, first.generation);
        let cleared = book
            .replace(
                "/d:0/i:0/p:0/a:1",
                "jwa_fixture_generation_1",
                EventRuleSet::default(),
            )
            .unwrap();
        assert!(cleared.changed);
        assert!(book
            .commit("/d:0/i:0/p:0/a:0/t:1/j:job", &[JobEventKind::Settled],)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn source_event_book_can_retire_a_receiver_without_its_admission_token() {
        let mut book = SourceEventBook::default();
        let recipient = "/d:0/i:0/p:0/a:1";
        let first = book
            .replace(
                recipient,
                "jwa_fixture",
                EventRuleSet::new([EventRule::new(JobEventKind::Settled, JobWakeMode::Queue)])
                    .unwrap(),
            )
            .unwrap();
        let retired = book.retire_recipient(recipient).unwrap();
        assert!(retired.changed);
        assert!(!retired.active);
        assert!(retired.generation > first.generation);
        assert_eq!(book.generation_for(recipient), None);
        assert!(!book.retire_recipient(recipient).unwrap().changed);
    }
}
