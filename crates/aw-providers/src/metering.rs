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

/// Metadata at the physical HTTP handoff. A proposal is not evidence of a
/// send. Match it to the started and finished notifications by `id`.
#[cfg(feature = "http")]
#[derive(Clone, Copy)]
pub struct SendRequest<'a> {
    pub id: AttemptId,
    pub connection: &'a str,
    pub destination: Option<&'a str>,
    pub model: &'a str,
    pub context: Option<&'a InvocationContext>,
    pub compaction: Option<&'a crate::provider::compaction::CompactIntent>,
}

#[cfg(feature = "http")]
impl Attempt {
    fn request(&self) -> SendRequest<'_> {
        SendRequest {
            id: self.id,
            connection: &self.connection,
            destination: self.destination.as_deref(),
            model: &self.requested_model,
            context: self.context.as_ref(),
            compaction: self.compaction.as_deref(),
        }
    }
}

#[cfg(feature = "http")]
type SendHook<T> = Arc<dyn Fn(SendRequest<'_>) -> T + Send + Sync>;

/// One callback per attempted HTTP dispatch, including dropped futures.
/// Use a nonblocking local sink. No credentials or response text are sent.
#[derive(Clone)]
#[cfg(any(test, feature = "http"))]
pub struct Meter {
    connection: String,
    rates: Arc<std::collections::BTreeMap<String, crate::catalog::PinnedQuote>>,
    notify: Arc<dyn Fn(Attempt) + Send + Sync>,
    #[cfg(feature = "http")]
    gate: Option<SendHook<bool>>,
    #[cfg(feature = "http")]
    started: Option<SendHook<()>>,
}

#[cfg(any(test, feature = "http"))]
impl Meter {
    pub fn new(connection: &str, notify: impl Fn(Attempt) + Send + Sync + 'static) -> Result<Self> {
        crate::config::validate_profile_name(connection)?;
        Ok(Self {
            connection: connection.into(),
            notify: Arc::new(notify),
            #[cfg(feature = "http")]
            gate: None,
            #[cfg(feature = "http")]
            started: None,
            rates: Default::default(),
        })
    }

    /// Additional synchronous veto before final authority checks. No I/O,
    /// deferral or retries. False or panic denies; true grants nothing.
    #[cfg(feature = "http")]
    pub fn before_send(
        mut self,
        gate: impl Fn(SendRequest<'_>) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.gate = Some(Arc::new(gate));
        self
    }

    /// Nonblocking observation after first transport poll, not a veto or an ACK.
    #[cfg(feature = "http")]
    pub fn on_started(mut self, notify: impl Fn(SendRequest<'_>) + Send + Sync + 'static) -> Self {
        self.started = Some(Arc::new(notify));
        self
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

    #[cfg(test)]
    pub(crate) fn begin(
        &self,
        profile: &Profile,
        model: &str,
        turn: Option<(&InvocationContext, &TurnOptions)>,
        key: Option<&str>,
    ) -> Pending<'_> {
        let mut attempt = self.prepare(profile, model, turn, key);
        attempt.start();
        attempt
    }

    pub(crate) fn prepare(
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
            started_at: None,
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
            started: false,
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
    started: bool,
}

#[cfg(any(test, feature = "http"))]
impl Pending<'_> {
    fn start(&mut self) {
        self.started = true;
        self.report.as_mut().expect("live attempt").started_at = crate::catalog::now().ok();
    }

    #[cfg(feature = "http")]
    pub(crate) fn check(&self) -> Result<()> {
        if let Some(gate) = &self.meter.gate {
            let request = self.report.as_ref().expect("live attempt").request();
            if !std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| gate(request)))
                .unwrap_or(false)
            {
                return Err(Error::Denied("HTTP handoff withheld"));
            }
        }
        Ok(())
    }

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
        if !self.started {
            return;
        }
        if let Some(mut report) = self.report.take() {
            report.observation.check_totals(report.outcome);
            // A failing observer must not replace an already paid answer.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                (self.meter.notify)(*report)
            }));
        }
    }
}

/// No application callback between final revalidation and transport entry.
#[cfg(feature = "http")]
pub(crate) async fn send(
    request: reqwest::RequestBuilder,
    attempt: Option<&mut Pending<'_>>,
) -> reqwest::Result<reqwest::Response> {
    use std::future::{poll_fn, Future};
    let mut notify = attempt.and_then(|a| {
        a.start();
        a.meter
            .started
            .as_ref()
            .map(|f| (f, a.report.as_ref().expect("live attempt").request()))
    });
    let mut response = std::pin::pin!(request.send());
    poll_fn(move |cx| {
        let poll = response.as_mut().poll(cx);
        if let Some((f, request)) = notify.take() {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(request)));
        }
        poll
    })
    .await
}
