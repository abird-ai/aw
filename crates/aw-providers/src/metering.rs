//! Optional, executor-local HTTP observations. Not an authorization, journal,
//! receipt or budget. No implicit catalog lookup or durable serialization.
pub(crate) mod chat;
mod estimate;
mod observation;
#[cfg(test)]
mod tests;
use crate::{
    config::{Dialect, Protocol},
    Error, Result,
};
use aw_agent_core::InvocationContext;
pub use estimate::{estimate, Comparison, CreditPolicy, Estimate, Gap, Line, Quote};
pub use observation::{Breakdown, Observation};
use serde::Serialize;
#[cfg(any(test, feature = "http"))]
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};
#[cfg(any(test, feature = "http"))]
use {crate::config::Profile, aw_agent_core::TurnOptions};

/// An optional detail object and the counter it is expected to contain.
/// Malformed counters fail protocol validation, independently of this view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail<T> {
    Absent,
    Null,
    /// An object was supplied without the requested counter.
    Incomplete,
    Value(T),
}

impl<T> Detail<T> {
    /// Omission is allowed; a supplied object must contain the counter.
    pub fn valid_if_present(&self) -> bool {
        matches!(self, Self::Absent | Self::Value(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Currency {
    Usd,
    OpenRouterCredits,
}

/// Exact trillionths of the stated unit, never a floating point balance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Charge {
    pub currency: Currency,
    pub pico: u64,
}

impl Charge {
    pub fn parse(currency: Currency, decimal: &str) -> Result<Self> {
        let pico = parse_pico(decimal).ok_or_else(|| {
            Error::Config(
                "amount must be nonnegative and exactly representable in trillionths".into(),
            )
        })?;
        Ok(Self { currency, pico })
    }
}

pub(crate) fn parse_pico(raw: &str) -> Option<u64> {
    if raw.is_empty() || raw.len() > 48 {
        return None;
    }
    let (decimal, exponent) = match raw.split_once(['e', 'E']) {
        Some((mantissa, e)) => (mantissa, e.parse::<i8>().ok()?),
        None => (raw, 0),
    };
    let (whole, fraction) = decimal.split_once('.').unwrap_or((decimal, ""));
    if whole.is_empty()
        || (fraction.is_empty() && decimal.contains('.'))
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let mut digits = format!("{whole}{fraction}");
    let mut power = 12 + i32::from(exponent) - fraction.len() as i32;
    while digits.ends_with('0') {
        digits.pop();
        power += 1;
    }
    if digits.is_empty() {
        return Some(0);
    }
    digits
        .parse::<u64>()
        .ok()?
        .checked_mul(10u64.checked_pow(power.try_into().ok()?)?)
}

/// Process-local correlation only. Journal identities (when present) remain
/// the original Session/branch, purpose, Turn and attempt ordinal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct AttemptId(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The HTTP stream reached its protocol terminal, not necessarily a
    /// successful answer or a committed Turn.
    Terminal,
    /// Includes timeouts, cancellation, transport loss and protocol errors.
    Unconfirmed,
}

#[derive(Debug, Clone, Serialize)]
pub struct Attempt {
    pub id: AttemptId,
    pub connection: String,
    /// Configured endpoint and auth references, not the secret or a credential verifier.
    pub destination: Option<String>,
    pub context: Option<InvocationContext>,
    /// Standalone compaction is a separate paid operation, not a chat ordinal.
    #[cfg(feature = "http")]
    pub compaction: Option<Box<crate::provider::compaction::CompactIntent>>,
    pub requested_model: String,
    pub protocol: Protocol,
    pub dialect: Dialect,
    pub started_at: Option<u64>,
    pub outcome: Outcome,
    pub observation: Observation,
    /// Selected before sending. Never looked up again during settlement.
    pub quote: Option<Quote>,
}

impl Attempt {
    /// Attach a later observation to the original local attempt. Never
    /// overwrite a different charge, or let a retry absorb its predecessor.
    pub fn record_charge(&mut self, id: AttemptId, charge: Charge) -> Result<()> {
        if self.id != id
            || self.observation.invalid_charge
            || self
                .observation
                .reported_charge
                .is_some_and(|old| old != charge)
        {
            return Err(Error::Conflict("charge conflicts with original attempt"));
        }
        self.observation.reported_charge = Some(charge);
        Ok(())
    }
}

/// One callback per attempted HTTP dispatch, including dropped futures.
/// Use a nonblocking local sink. No credentials or response text are sent.
#[derive(Clone)]
#[cfg(any(test, feature = "http"))]
pub struct Meter {
    connection: String,
    rates: Arc<std::collections::BTreeMap<String, crate::catalog::PinnedQuote>>,
    notify: Arc<dyn Fn(Attempt) + Send + Sync>,
}

#[cfg(any(test, feature = "http"))]
impl Meter {
    pub fn new(connection: &str, notify: impl Fn(Attempt) + Send + Sync + 'static) -> Result<Self> {
        crate::config::validate_profile_name(connection)?;
        Ok(Self {
            connection: connection.into(),
            notify: Arc::new(notify),
            rates: Default::default(),
        })
    }

    /// Explicit offline preparation. Never run from an Agent admission hook.
    pub fn with_rates(
        mut self,
        cache: &crate::catalog::Cache,
        profile: &Profile,
        model: &str,
    ) -> Result<Self> {
        if self.rates.len() >= 128 {
            return Err(Error::Limit("at most 128 pinned model quotes"));
        }
        let selected = cache
            .clone()
            .for_connection(&self.connection)?
            .pinned_quote(profile, model)?
            .ok_or(Error::Unavailable("no rate card for selected model"))?;
        if Arc::make_mut(&mut self.rates)
            .insert(model.into(), selected)
            .is_some()
        {
            return Err(Error::Conflict("model already has a pinned quote"));
        }
        Ok(self)
    }

    pub(crate) fn begin(
        &self,
        profile: &Profile,
        model: &str,
        turn: Option<(&InvocationContext, &TurnOptions)>,
        key: Option<&str>,
    ) -> Pending<'_> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let adapter = profile.adapter();
        let destination = crate::config::destination_fingerprint(profile).ok();
        let quote = self
            .rates
            .get(model)
            .and_then(|q| q.for_request(destination.as_deref()?, key));
        let usage = Breakdown {
            input_images: Some(0),
            ..Default::default()
        };
        #[cfg(feature = "prompt-image")]
        let usage = turn.map_or(usage, |(_, options)| Breakdown::for_prompt(options));
        let report = Attempt {
            id: AttemptId(NEXT.fetch_add(1, Ordering::Relaxed)),
            connection: self.connection.clone(),
            destination,
            context: turn.map(|(ctx, _)| ctx.clone()),
            #[cfg(feature = "http")]
            compaction: None,
            requested_model: model.to_owned(),
            protocol: adapter.protocol,
            dialect: adapter.dialect,
            started_at: crate::catalog::now().ok(),
            outcome: Outcome::Unconfirmed,
            quote,
            observation: Observation {
                usage,
                router: adapter.dialect == Dialect::Openrouter,
                ..Default::default()
            },
        };
        Pending {
            meter: self,
            report: Some(Box::new(report)),
        }
    }
}

#[cfg(feature = "prompt-image")]
#[cfg(any(test, feature = "http"))]
impl Breakdown {
    fn for_prompt(options: &TurnOptions) -> Self {
        let mut usage = Self::default();
        let mut images = u64::from(options.image.is_some());
        for part in &options.parts {
            if let aw_agent_core::PromptPart::Media(media) = part {
                match media.mime_type().split_once('/') {
                    Some(("image", _)) => images += 1,
                    Some(("audio", _)) => usage.sent_audio = true,
                    Some(("video", _)) => usage.sent_video = true,
                    _ => {}
                }
            }
        }
        usage.input_images = Some(images);
        usage
    }
}

#[cfg(any(test, feature = "http"))]
pub(crate) struct Pending<'a> {
    meter: &'a Meter,
    report: Option<Box<Attempt>>,
}

#[cfg(any(test, feature = "http"))]
impl Pending<'_> {
    #[cfg(feature = "http")]
    pub(crate) fn compact(&mut self, intent: &crate::provider::compaction::CompactIntent) {
        let report = self.report.as_mut().expect("live attempt");
        report.compaction = Some(Box::new(intent.clone()));
        // Generation rates need not cover a different operation.
        report.quote = None;
        report.observation.usage.input_images = None;
    }

    pub(crate) fn observation(&mut self) -> &mut Observation {
        &mut self.report.as_mut().expect("live attempt").observation
    }
    pub(crate) fn terminal(&mut self, usage: &aw_agent_core::completion::Usage) {
        let report = self.report.as_mut().expect("live attempt");
        report.observation.usage.totals.clone_from(usage);
        report.outcome = Outcome::Terminal;
    }
}
#[cfg(any(test, feature = "http"))]
impl Drop for Pending<'_> {
    fn drop(&mut self) {
        if let Some(mut report) = self.report.take() {
            report.observation.check_totals(report.outcome);
            // A failing observer must not replace an already paid answer.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                (self.meter.notify)(*report)
            }));
        }
    }
}
