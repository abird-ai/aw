//! Data for a new opening-step attempt, separate from in-Turn pre-dispatch retries.
use super::{FileConfig, PolicySource};
use crate::{Error, Result};
use aw_agent_core::retry::{Backoff, Restart};
use serde::{Deserialize, Serialize};

// Total attempts in a durable operation, including the original.
const MAX_ATTEMPTS: u32 = 16;
// Must fit in signed microseconds.
const MAX_ELAPSED_MS: u64 = i64::MAX as u64 / 1_000;

/// Sparse preferences or ceilings. Omit to inherit; zero disables periodic waits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ScheduledRetry {
    pub autonomous: Option<bool>,
    pub restart: Option<Restart>,
    pub max_attempts: Option<u32>,
    /// Bound the wait to any retry from the original operation's creation.
    pub max_elapsed_ms: Option<u64>,
    pub initial_ms: Option<u64>,
    pub maximum_ms: Option<u64>,
    pub periodic_ms: Option<u64>,
}

impl ScheduledRetry {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }

    pub(super) fn validate(&self) -> Result<()> {
        if self
            .max_attempts
            .is_some_and(|n| !(1..=MAX_ATTEMPTS).contains(&n))
        {
            return Err(Error::Config(
                "scheduled retry max_attempts must be 1..=16".into(),
            ));
        }
        if self
            .max_elapsed_ms
            .is_some_and(|ms| !(1..=MAX_ELAPSED_MS).contains(&ms))
        {
            return Err(Error::Config(format!(
                "scheduled retry max_elapsed_ms must be 1..={MAX_ELAPSED_MS}"
            )));
        }
        // Check only supplied bounds here. Inherited values are known at resolution.
        let initial_ms = self.initial_ms.unwrap_or(1);
        Backoff {
            initial_ms,
            maximum_ms: self.maximum_ms.unwrap_or(initial_ms),
            periodic_ms: self.periodic_ms.filter(|&ms| ms != 0),
        }
        .validate()?;
        Ok(())
    }
}

/// Last matching preference and first owner of the tightest configured ceiling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScheduledRetrySource {
    pub preference: Option<PolicySource>,
    pub limited_by: Option<PolicySource>,
}

/// Resolved preferences, not authorization to start work or repeat unknown effects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScheduledRetrySettings {
    pub autonomous: bool,
    pub restart: Restart,
    pub max_attempts: u32,
    /// From operation creation to any retry, not a timeout on in-flight work.
    pub max_elapsed_ms: Option<u64>,
    pub backoff: Backoff,
    /// Intersected ceilings only, without defaults or preferences.
    /// For autonomy, `Some(false)` vetoes retries; `Some(true)` does not opt in.
    pub limits: ScheduledRetry,
    pub autonomous_source: ScheduledRetrySource,
    pub restart_source: ScheduledRetrySource,
    pub attempts_source: ScheduledRetrySource,
    pub elapsed_source: ScheduledRetrySource,
    pub initial_source: ScheduledRetrySource,
    pub maximum_source: ScheduledRetrySource,
    pub periodic_source: ScheduledRetrySource,
}

struct Field<T> {
    preference: T,
    ceiling: Option<T>,
    source: ScheduledRetrySource,
}

impl<T: Copy + Ord> Field<T> {
    fn new(default: T) -> Self {
        Self {
            preference: default,
            ceiling: None,
            source: ScheduledRetrySource::default(),
        }
    }

    fn apply(&mut self, source: PolicySource, preference: Option<T>, limit: Option<T>) {
        if let Some(value) = preference {
            self.preference = value;
            self.source.preference = Some(source);
        }
        if let Some(cap) = limit.filter(|cap| self.ceiling.is_none_or(|prior| *cap < prior)) {
            self.ceiling = Some(cap);
            self.source.limited_by = Some(source);
        }
    }

    fn value(&self) -> T {
        self.ceiling
            .map_or(self.preference, |cap| cap.min(self.preference))
    }
}

impl FileConfig {
    /// Resolve only the host-selected scope. Neither timing nor limits opt in.
    pub fn scheduled_retry_settings(&self) -> Result<ScheduledRetrySettings> {
        let mut autonomous = Field::new(false);
        let mut restart = Field::new(Restart::default());
        let mut attempts = Field::new(MAX_ATTEMPTS);
        // Unbounded sorts above every valid ceiling.
        let mut elapsed = Field::new(u64::MAX);
        let mut initial = Field::new(1_000);
        let mut maximum = Field::new(60_000);
        let mut periodic = Field::new(0);
        for (source, layer) in self.model_policy.for_scope(&self.model_scope) {
            let p = &layer.scheduled_retry;
            let cap = &layer.scheduled_retry_limits;
            p.validate()?;
            cap.validate()?;
            autonomous.apply(source, p.autonomous, cap.autonomous);
            restart.apply(source, p.restart, cap.restart);
            attempts.apply(source, p.max_attempts, cap.max_attempts);
            elapsed.apply(source, p.max_elapsed_ms, cap.max_elapsed_ms);
            initial.apply(source, p.initial_ms, cap.initial_ms);
            maximum.apply(source, p.maximum_ms, cap.maximum_ms);
            periodic.apply(source, p.periodic_ms, cap.periodic_ms);
        }
        let limits = ScheduledRetry {
            autonomous: autonomous.ceiling,
            restart: restart.ceiling,
            max_attempts: attempts.ceiling,
            max_elapsed_ms: elapsed.ceiling,
            initial_ms: initial.ceiling,
            maximum_ms: maximum.ceiling,
            periodic_ms: periodic.ceiling,
        };
        let backoff = Backoff {
            initial_ms: initial.value(),
            maximum_ms: maximum.value(),
            periodic_ms: Some(periodic.value()).filter(|&ms| ms != 0),
        }
        .validate()?;
        Ok(ScheduledRetrySettings {
            autonomous: autonomous.value(),
            restart: restart.value(),
            max_attempts: attempts.value(),
            max_elapsed_ms: Some(elapsed.value()).filter(|&ms| ms != u64::MAX),
            backoff,
            limits,
            autonomous_source: autonomous.source,
            restart_source: restart.source,
            attempts_source: attempts.source,
            elapsed_source: elapsed.source,
            initial_source: initial.source,
            maximum_source: maximum.source,
            periodic_source: periodic.source,
        })
    }
}
