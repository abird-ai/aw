//! Explicit, bounded provider-attempt decisions. Retrying can bill the user
//! twice unless a TRUSTED provider adapter proves the first attempt never
//! dispatched. Transport timeouts, HTTP errors, partial streams and tool
//! effects do not meet that proof and are never automatically replayed.
use crate::{error::ProviderLimit, Error, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const MAX_PRE_DISPATCH_RETRIES: u8 = 2;
pub const MAX_PROVIDER_ATTEMPTS_PER_TURN: u32 = 32;

/// Startup preference in ceiling order (lower is stricter), not a dispatch grant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Restart {
    Off,
    #[default]
    Ask,
    ResumeSafe,
    /// Only for a separately armed autonomous attempt with consent and exact evidence.
    RetryLast,
}

/// Bounded failure evidence. No response body, provider URL or credential.
/// This classifies the reason to wait; it never proves non-dispatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    BeforeDispatch,
    Transport,
    Timeout,
    Server,
    RateOrQuota,
    RateLimited,
    QuotaExhausted,
    CreditExhausted,
    PaymentRequired,
    Credentials,
    Access,
    InvalidRequest,
    Cancelled,
    Other,
}

impl Failure {
    pub fn classify(error: &Error) -> Self {
        match error {
            Error::BeforeDispatch(_) => Self::BeforeDispatch,
            Error::Transport(_) => Self::Transport,
            Error::Timeout => Self::Timeout,
            Error::Cancelled => Self::Cancelled,
            Error::Http { status, limit, .. } => match (*status, *limit) {
                (429, Some(ProviderLimit::Rate)) => Self::RateLimited,
                (400 | 402 | 429, Some(ProviderLimit::Quota)) => Self::QuotaExhausted,
                (400 | 402 | 429, Some(ProviderLimit::Credit)) => Self::CreditExhausted,
                (401, _) => Self::Credentials,
                (402, _) => Self::PaymentRequired,
                (403, _) => Self::Access,
                (408 | 504, _) => Self::Timeout,
                (429, _) => Self::RateOrQuota,
                (500..=599, _) => Self::Server,
                _ => Self::InvalidRequest,
            },
            _ => Self::Other,
        }
    }
}

/// Live settlement can only delay or suppress a retry authorized separately
/// by the journal owner. Missing evidence never upgrades dispatch certainty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FailureEvidence {
    pub cause: Failure,
    pub not_before: Option<SystemTime>,
}

impl FailureEvidence {
    pub fn from_error(error: &Error) -> Self {
        Self {
            cause: Failure::classify(error),
            not_before: match error {
                Error::Http { retry_after, .. } => *retry_after,
                _ => None,
            },
        }
    }

    /// Durable Unix microseconds. Never round a provider floor down.
    pub fn not_before_micros(self) -> Option<i64> {
        let elapsed = self.not_before?.duration_since(UNIX_EPOCH).ok()?;
        Some(i64::try_from(elapsed.as_nanos().div_ceil(1000)).unwrap_or(i64::MAX))
    }

    pub fn temporary(self) -> bool {
        match self.cause {
            Failure::BeforeDispatch | Failure::Transport | Failure::Timeout | Failure::Server => {
                true
            }
            // Timing alone doesn't distinguish a throttle from depleted credit.
            Failure::RateLimited => self.not_before.is_some(),
            _ => false,
        }
    }
}

/// Bounded recovery guidance. Neither a deadline nor a failure class
/// establishes the charge, grants a retry or promises a scheduled wake.
impl std::fmt::Display for FailureEvidence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.cause {
            Failure::BeforeDispatch => "The last request was not dispatched.",
            Failure::Transport => "Provider transport failed.",
            Failure::Timeout => "The request timed out.",
            Failure::Server => "Provider server error.",
            Failure::RateOrQuota => {
                "Provider limit unclear. Check rate limits and available quota."
            }
            Failure::RateLimited if self.not_before.is_none() => {
                "Provider rate limit reached. No verified reset time."
            }
            Failure::RateLimited => "Provider rate limit reached.",
            Failure::QuotaExhausted => "Provider quota exhausted. Wait for renewal or check quota.",
            Failure::CreditExhausted => "Insufficient provider credit. Replenish before retrying.",
            Failure::PaymentRequired => "Payment required. Check provider billing.",
            Failure::Credentials => "Provider authentication failed. Check credentials.",
            Failure::Access => "Provider access denied. Check permissions.",
            Failure::InvalidRequest => "Provider rejected the request. Check request settings.",
            Failure::Cancelled => "Stopped locally. The provider may still finish the request.",
            Failure::Other => "Failure cause unclassified.",
        })?;
        if let Some(at) = self.not_before_micros() {
            if let Some(utc) = DateTime::<Utc>::from_timestamp_micros(at) {
                write!(f, " Do not retry before {utc}.")?;
            } else {
                f.write_str(" Provider wait exceeds the supported date range.")?;
            }
        }
        Ok(())
    }
}

/// An absolute provider reset with an explicit offset. Do not silently
/// truncate sub-nanosecond precision or normalize a leap second.
pub fn reset_at_rfc3339(raw: &str) -> Option<SystemTime> {
    if raw.len() > 35
        || raw
            .split_once('.')
            .is_some_and(|(_, tail)| tail.bytes().take_while(u8::is_ascii_digit).count() > 9)
    {
        return None;
    }
    let at = DateTime::parse_from_rfc3339(raw).ok()?;
    let secs = u64::try_from(at.timestamp()).ok()?;
    let nanos = at.timestamp_subsec_nanos();
    if nanos >= 1_000_000_000 {
        return None;
    }
    UNIX_EPOCH.checked_add(Duration::new(secs, nanos))
}

/// One-based failed attempt. Also used by SQLite's existing retry policy.
pub fn backoff_ms(initial: u64, maximum: u64, attempts: u32) -> u64 {
    if initial == 0 {
        return 0;
    }
    1u64.checked_shl(attempts.saturating_sub(1))
        .map_or(maximum, |scale| initial.saturating_mul(scale).min(maximum))
}

/// Timing only, never permission to repeat a request. The owner chooses the
/// sample once and keeps the resulting deadline, not a fresh delay on reopen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Backoff {
    pub initial_ms: u64,
    pub maximum_ms: u64,
    pub periodic_ms: Option<u64>,
}
impl Default for Backoff {
    fn default() -> Self {
        Self {
            initial_ms: 2000,
            maximum_ms: 60_000,
            periodic_ms: Some(1_800_000),
        }
    }
}

impl Backoff {
    pub const MAX_DELAY_MS: u64 = 86_400_000;

    pub fn validate(self) -> Result<Self> {
        if self.initial_ms == 0
            || self.initial_ms > self.maximum_ms
            || self.maximum_ms > Self::MAX_DELAY_MS
            || self
                .periodic_ms
                .is_some_and(|ms| !(self.maximum_ms..=Self::MAX_DELAY_MS).contains(&ms))
        {
            return Err(Error::Config(
                "invalid retry delay or periodic interval".into(),
            ));
        }
        Ok(self)
    }

    /// Raw delay for a one-based failure under an already validated policy.
    /// After the first capped step, only periodic wakes remain (no jitter).
    pub fn delay_ms(self, failed: u32, jitter: u64) -> Option<u64> {
        if failed > 1 && backoff_ms(self.initial_ms, self.maximum_ms, failed - 1) == self.maximum_ms
        {
            return self.periodic_ms;
        }
        let ms = backoff_ms(self.initial_ms, self.maximum_ms, failed);
        Some(ms - jitter % (ms / 10 + 1))
    }

    /// One capped exponential step, then optional periodic wakes. Jitter
    /// applies to short delays only; never move earlier than Retry-After.
    pub fn next(
        self,
        failed: u32,
        now: SystemTime,
        not_before: Option<SystemTime>,
        jitter: u64,
    ) -> Result<Option<SystemTime>> {
        self.validate()?;
        if failed == 0 {
            return Err(Error::Config("expected a failed attempt".into()));
        }
        let Some(delay) = self.delay_ms(failed, jitter) else {
            return Ok(None);
        };
        let due = now
            .checked_add(Duration::from_millis(delay))
            .ok_or(Error::Limit("retry deadline overflow"))?;
        Ok(Some(not_before.map_or(due, |at| at.max(due))))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Extra attempts beyond the first, not an implicit provider/tool grant.
    /// Zero by default; a trusted host can opt in to max 2.
    pub pre_dispatch_retries: u8,
    /// First delay within the original Turn deadline. Zero means immediate.
    pub initial_delay_ms: u32,
}
impl RetryPolicy {
    pub fn new(retries: u8) -> Result<Self> {
        Self {
            pre_dispatch_retries: retries,
            ..Self::default()
        }
        .validate()
    }

    pub fn validate(self) -> Result<Self> {
        if self.pre_dispatch_retries > MAX_PRE_DISPATCH_RETRIES {
            return Err(Error::Config(
                "provider pre-dispatch retry ceiling must be 0..2".into(),
            ));
        }
        if self.initial_delay_ms > 60_000 {
            return Err(Error::Config(
                "pre-dispatch retry delay must be 0..60000 ms".into(),
            ));
        }
        Ok(self)
    }
    /// The ONLY automatic retry predicate. No bytes can have been streamed,
    /// the adapter must explicitly attest BeforeDispatch, and the journaled
    /// attempt/turn budget must not be exceeded.
    pub fn allow(&self, error: &Error, streamed: bool, extra_used: u8, ordinal: u32) -> bool {
        matches!(error, Error::BeforeDispatch(_))
            && !streamed
            && extra_used < self.pre_dispatch_retries
            && ordinal < MAX_PROVIDER_ATTEMPTS_PER_TURN
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deadlines_transition_to_periodic_without_shortening_server_waits() {
        use std::time::{Duration, UNIX_EPOCH as now};
        let b = Backoff::default();
        for (n, secs) in [2, 4, 8, 16, 32, 60, 1800, 1800].into_iter().enumerate() {
            assert_eq!(
                b.next(n as u32 + 1, now, None, 0).unwrap(),
                Some(now + Duration::from_secs(secs))
            );
        }
        let reset = now + Duration::from_secs(3600);
        assert_eq!(b.next(1, now, Some(reset), 37).unwrap(), Some(reset));
        assert_eq!(
            Backoff {
                periodic_ms: None,
                ..b
            }
            .next(7, now, None, 0)
            .unwrap(),
            None
        );
        assert_eq!(backoff_ms(10, 123, u32::MAX), 123);
    }

    #[test]
    fn ambiguity_cannot_trigger_invisible_retry() {
        let policy = RetryPolicy::new(2).unwrap();
        assert!(policy.allow(&Error::BeforeDispatch("fixture"), false, 0, 1));
        assert!(!policy.allow(&Error::BeforeDispatch("fixture"), true, 0, 1));
        assert!(!policy.allow(&Error::BeforeDispatch("fixture"), false, 2, 1));
        assert!(!policy.allow(&Error::BeforeDispatch("fixture"), false, 0, 32));
        assert!(!policy.allow(&Error::Timeout, false, 0, 1));
        assert!(!policy.allow(
            &Error::Http {
                status: 429,
                hint: "throttle",
                limit: None,
                retry_after: None,
            },
            false,
            0,
            1
        ));
        assert!(!policy.allow(&Error::Transport("maybe sent"), false, 0, 1));
        assert!(!policy.allow(&Error::Cancelled, false, 0, 1));
        assert!(!RetryPolicy::default().allow(&Error::BeforeDispatch("fixture"), false, 0, 1));
        assert!(RetryPolicy::new(3).is_err());
    }
}
