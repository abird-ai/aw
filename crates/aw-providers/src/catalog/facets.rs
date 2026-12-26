//! Observations only. Preserve absent vs. empty lists and the provider's
//! exact decimal strings; do not silently round a rate into an estimate.
use super::{parse_usd_per_token, PriceOrigin, Pricing};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModelFacets {
    pub input_modalities: Option<Vec<String>>,
    pub output_modalities: Option<Vec<String>>,
    /// Normalized controls for snapshot admission, not raw native field names.
    pub supported_parameters: Option<Vec<String>>,
    pub reasoning: Option<ReasoningInfo>,
    pub tariff: Option<ReportedTariff>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReasoningInfo {
    pub mandatory: Option<bool>,
    pub default_enabled: Option<bool>,
    pub default_effort: Option<String>,
    pub supported_efforts: Option<Vec<Option<String>>>,
    pub supports_max_tokens: Option<bool>,
}

impl ModelFacets {
    // The absence of a list is not an empty list.
    pub(super) fn parameter(&self, name: &str) -> Option<bool> {
        self.supported_parameters
            .as_ref()
            .map(|params| params.iter().any(|p| p == name))
    }

    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn validate(&self) -> Result<()> {
        fn label(s: &str) -> bool {
            !s.trim().is_empty() && s.len() <= 128 && !s.chars().any(char::is_control)
        }
        for list in [
            &self.input_modalities,
            &self.output_modalities,
            &self.supported_parameters,
        ]
        .into_iter()
        .flatten()
        {
            if list.len() > 128 || list.iter().any(|s| !label(s)) {
                return Err(Error::Protocol("invalid model parameters or modalities"));
            }
        }
        if let Some(r) = &self.reasoning {
            if r.default_effort.as_deref().is_some_and(|s| !label(s))
                || r.supported_efforts
                    .as_ref()
                    .is_some_and(|list| list.len() > 32 || list.iter().flatten().any(|s| !label(s)))
            {
                return Err(Error::Protocol("invalid reasoning effort description"));
            }
        }
        if let Some(tariff) = &self.tariff {
            tariff.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RateUnit {
    InputToken,
    OutputToken,
    CacheReadToken,
    CacheWriteToken,
    CacheWriteToken5m,
    CacheWriteToken30m,
    CacheWriteToken1h,
    CacheWriteToken12h,
    ReasoningToken,
    AudioInputToken,
    AudioOutputToken,
    VideoInputToken,
    CachedAudioInputToken,
    ImageInput,
    ImageOutput,
    ImageToken,
    Request,
    WebSearch,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportedRate {
    Usd(String),
    Dynamic,
}

/// Base prices, not a quote for an upstream, tier or billable attempt.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportedTariff {
    pub per_unit: BTreeMap<RateUnit, ReportedRate>,
    pub conditional: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<RateRule>,
    pub discounted: bool,
}

/// Sparse overrides of base USD prices. Prompt thresholds are exclusive.
/// UTC windows are half-open HHMM and may wrap across midnight.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RateRule {
    pub min_prompt_tokens: Option<u64>,
    pub utc_start: Option<u16>,
    pub utc_end: Option<u16>,
    pub utc_days: Option<Vec<String>>,
    pub per_unit: BTreeMap<RateUnit, ReportedRate>,
}

const DAYS: [&str; 7] = [
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
];

impl RateRule {
    pub(crate) fn applies(&self, at: Option<u64>, tokens: Option<u64>) -> Option<bool> {
        // Either condition can rule out a band even when the other is unknown.
        let prompt_matches = match self.min_prompt_tokens {
            Some(limit) => tokens.map(|n| n > limit),
            None => Some(true),
        };
        if prompt_matches == Some(false) {
            return Some(false);
        }
        if self.utc_days.is_some() || self.utc_start.is_some() {
            let seconds = at?;
            let day = DAYS[((seconds / 86400) % 7) as usize];
            if self
                .utc_days
                .as_ref()
                .is_some_and(|days| !days.iter().any(|d| d == day))
            {
                return Some(false);
            }
            if let (Some(start), Some(end)) = (self.utc_start, self.utc_end) {
                let clock = ((seconds % 86400) / 3600 * 100 + seconds / 60 % 60) as u16;
                let inside = if start < end {
                    (start..end).contains(&clock)
                } else {
                    clock >= start || clock < end
                };
                if !inside {
                    return Some(false);
                }
            }
        }
        prompt_matches
    }
}

impl ReportedTariff {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.rules.len() > 32 || (!self.conditional && !self.rules.is_empty()) {
            return Err(Error::Limit("invalid tariff rule count"));
        }
        for rule in &self.rules {
            if rule.utc_start.is_some() != rule.utc_end.is_some()
                || rule
                    .utc_start
                    .is_some_and(|start| Some(start) == rule.utc_end)
                || [rule.utc_start, rule.utc_end]
                    .into_iter()
                    .flatten()
                    .any(|x| x >= 2400 || x % 100 >= 60)
                || rule.utc_days.as_ref().is_some_and(|days| {
                    days.is_empty()
                        || days.len() > 7
                        || days.iter().any(|d| !DAYS.contains(&d.as_str()))
                })
            {
                return Err(Error::Protocol("invalid conditional price window"));
            }
        }
        for rate in self
            .per_unit
            .values()
            .chain(self.rules.iter().flat_map(|r| r.per_unit.values()))
        {
            if let ReportedRate::Usd(raw) = rate {
                // Preserve scientific notation for display even when the
                // fixed-point estimator cannot represent that quote.
                let (decimal, exponent) = raw
                    .split_once(['e', 'E'])
                    .map_or((raw.as_str(), None), |(v, e)| (v, Some(e)));
                let (whole, fraction) = decimal.split_once('.').unwrap_or((decimal, "0"));
                if raw.len() > 48
                    || whole.is_empty()
                    || fraction.is_empty()
                    || !whole
                        .bytes()
                        .chain(fraction.bytes())
                        .all(|b| b.is_ascii_digit())
                    || exponent.is_some_and(|e| e.parse::<i8>().is_err())
                {
                    return Err(Error::Protocol("invalid reported unit price"));
                }
            }
        }
        Ok(())
    }

    pub fn token_pricing(&self) -> Option<Pricing> {
        use RateUnit::*;
        let rate = |unit| match self.per_unit.get(&unit)? {
            ReportedRate::Usd(s) => parse_usd_per_token(s).ok(),
            ReportedRate::Dynamic => None,
        };
        if self.conditional
            || self.discounted
            || (self.per_unit.contains_key(&Request) && rate(Request) != Some(0))
        {
            return None;
        }
        Some(Pricing {
            input_micro_usd_per_mtok: rate(InputToken)?,
            output_micro_usd_per_mtok: rate(OutputToken)?,
            cache_read_micro_usd_per_mtok: rate(CacheReadToken),
            // Simple estimates set other lifetimes to zero but leave 5m unknown.
            cache_write_micro_usd_per_mtok: rate(CacheWriteToken)
                .filter(|_| !self.per_unit.contains_key(&CacheWriteToken5m)),
            origin: PriceOrigin::ProviderReported,
        })
    }
}
