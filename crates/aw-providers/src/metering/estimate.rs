//! Disjoint quantities, exact USD arithmetic and independent comparison.
//! Amounts are in pico-USD; round only the final ordinary display amount.
use super::{parse_pico, Attempt, Breakdown, Charge, Currency, Outcome};
use crate::catalog::{fresh_at, PriceOrigin, Pricing, RateUnit, ReportedRate, ReportedTariff};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use RateUnit::*;

#[derive(Clone, Debug, Serialize)]
pub struct Quote {
    pub model: String,
    pub origin: PriceOrigin,
    pub observed_at: Option<u64>,
    pub tariff: ReportedTariff,
}

/// The unit of the measurement is part of the price. Missing cache, audio
/// or reasoning rates do not fall through to ordinary input/output prices.
impl From<&Pricing> for ReportedTariff {
    fn from(price: &Pricing) -> Self {
        let mut card = Self::default();
        for (unit, value) in [
            (InputToken, Some(price.input_micro_usd_per_mtok)),
            (OutputToken, Some(price.output_micro_usd_per_mtok)),
            (CacheReadToken, price.cache_read_micro_usd_per_mtok),
            (CacheWriteToken, price.cache_write_micro_usd_per_mtok),
        ] {
            if let Some(pico) = value {
                let raw = format!(
                    "{}.{:012}",
                    pico / 1_000_000_000_000,
                    pico % 1_000_000_000_000
                );
                card.per_unit.insert(unit, ReportedRate::Usd(raw));
            }
        }
        card
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Gap {
    NoQuote,
    StaleQuote,
    UnresolvedRule,
    UnresolvedDiscount,
    MissingInput,
    MissingOutput,
    MissingDetail(RateUnit),
    InconsistentCounters,
    AmbiguousOverlap,
    UnknownWriteLifetime,
    MissingRate(RateUnit),
    DynamicRate(RateUnit),
    RatePrecision(RateUnit),
    Overflow,
    UnconfirmedStream,
    DifferentModel,
    ConflictingRoute,
    UnpricedTier,
    AdditionalWork,
    BringYourOwnKey,
}

#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub quantity: u64,
    pub unit_pico_usd: Option<u64>,
    pub amount_pico_usd: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Estimate {
    pub lines: BTreeMap<RateUnit, Line>,
    pub gaps: BTreeSet<Gap>,
    /// Only the priced lines. Not a lower bound or an invoice.
    pub subtotal_pico_usd: Option<u64>,
}

impl Estimate {
    pub fn total_pico_usd(&self) -> Option<u64> {
        if self.gaps.is_empty() {
            self.subtotal_pico_usd
        } else {
            None
        }
    }

    pub fn estimated_micro_usd(&self) -> Option<u64> {
        self.total_pico_usd()
            .map(|n| n / 1_000_000 + u64::from(n % 1_000_000 >= 500_000))
    }

    pub fn compare(&self, charge: Charge, credits: CreditPolicy) -> Option<Comparison> {
        if charge.currency == Currency::OpenRouterCredits && credits != CreditPolicy::AtUsdParity {
            return None;
        }
        let estimate = self.total_pico_usd()?;
        Some(Comparison {
            reported_minus_estimated_pico_usd: i128::from(charge.pico) - i128::from(estimate),
            nominal_credit_parity: charge.currency == Currency::OpenRouterCredits,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreditPolicy {
    UsdOnly,
    /// Explicit face-value comparison only, not a statement about how
    /// credits were bought, taxed, discounted or settled.
    AtUsdParity,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Comparison {
    #[serde(serialize_with = "signed_delta")]
    pub reported_minus_estimated_pico_usd: i128,
    pub nominal_credit_parity: bool,
}

// A delta may span -u64::MAX..=u64::MAX, outside JSON Value's signed range.
fn signed_delta<S: serde::Serializer>(n: &i128, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(n)
}

#[derive(Default)]
struct Evidence {
    saw_reasoning: bool,
    // Gemini adds reported thoughts to candidates. Chat splits inclusive output.
    additive_reasoning: bool,
    other_cache_reads: bool,
}

impl Attempt {
    pub fn estimate(&self) -> Estimate {
        let obs = &self.observation;
        let mut estimate = if obs.invalid_usage {
            // Keep the original counters for inspection, not for arithmetic.
            Estimate::default()
        } else {
            estimate_observed(
                self.quote.as_ref(),
                &obs.usage,
                self.started_at,
                Evidence {
                    saw_reasoning: obs.saw_reasoning,
                    additive_reasoning: self.protocol == crate::config::Protocol::Gemini,
                    other_cache_reads: obs.usage.cache_read.is_none()
                        && obs.has_other_cache_reads(),
                },
            )
        };
        for (condition, gap) in [
            (self.outcome != Outcome::Terminal, Gap::UnconfirmedStream),
            (obs.invalid_usage, Gap::InconsistentCounters),
            (obs.conflicting_route, Gap::ConflictingRoute),
            (
                obs.reported_model
                    .as_ref()
                    .is_some_and(|id| id != &self.requested_model),
                Gap::DifferentModel,
            ),
            (
                obs.service_tier
                    .as_deref()
                    .is_some_and(|s| !matches!(s, "default" | "standard")),
                Gap::UnpricedTier,
            ),
            (obs.additional_work, Gap::AdditionalWork),
            (obs.byok == Some(true), Gap::BringYourOwnKey),
        ] {
            if condition {
                estimate.gaps.insert(gap);
            }
        }
        estimate
    }

    pub fn compare(&self, credits: CreditPolicy) -> Option<Comparison> {
        if self.observation.invalid_charge {
            return None;
        }
        self.estimate()
            .compare(self.observation.reported_charge?, credits)
    }
}

impl Quote {
    pub fn fresh_at(&self, at: u64) -> Option<bool> {
        self.observed_at.map(|observed| fresh_at(observed, at))
    }
}

// Compare the same sparse units, not the spelling of exact USD amounts.
// Keep structural equality for dynamic or unrepresentable observations.
fn rates_agree(
    left: &BTreeMap<RateUnit, ReportedRate>,
    right: &BTreeMap<RateUnit, ReportedRate>,
) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .all(|(unit, rate)| match (rate, right.get(unit)) {
                (ReportedRate::Usd(a), Some(ReportedRate::Usd(b))) if a != b => {
                    parse_pico(a).is_some_and(|p| parse_pico(b) == Some(p))
                }
                (_, peer) => peer == Some(rate),
            })
}

impl ReportedTariff {
    pub fn estimate(&self, usage: &Breakdown, at: Option<u64>) -> Estimate {
        price_units(
            self.rates(at, usage.totals.input_tokens),
            usage,
            Evidence::default(),
        )
    }

    fn rates(
        &self,
        at: Option<u64>,
        prompt: Option<u64>,
    ) -> Result<BTreeMap<RateUnit, ReportedRate>, Gap> {
        let card = self;
        if card.discounted {
            return Err(Gap::UnresolvedDiscount);
        }
        if (card.conditional && card.rules.is_empty()) || card.validate().is_err() {
            return Err(Gap::UnresolvedRule);
        }
        let mut effective = card.per_unit.clone();
        let mut highest = None;
        let mut unresolved = false;
        for rule in &card.rules {
            let applies = rule.applies(at, prompt);
            if applies == Some(false) {
                continue;
            }
            if let Some(limit) = rule.min_prompt_tokens {
                match highest {
                    Some((old, _)) if limit < old => continue,
                    Some((old, rates)) if limit == old => {
                        unresolved |= !rates_agree(rates, &rule.per_unit)
                    }
                    _ => {
                        // Only the highest possible band needs a definite match.
                        highest = Some((limit, &rule.per_unit));
                        unresolved = false;
                    }
                }
                unresolved |= applies.is_none();
            } else if applies.is_none() {
                return Err(Gap::UnresolvedRule);
            } else {
                effective.extend(rule.per_unit.clone());
            }
        }
        if unresolved {
            return Err(Gap::UnresolvedRule);
        }
        if let Some((_, rates)) = highest {
            effective.extend(rates.clone());
        }
        Ok(effective)
    }
}

/// Evaluate at the request instant, never at settlement time.
pub fn estimate(quote: Option<&Quote>, usage: &Breakdown, at: Option<u64>) -> Estimate {
    estimate_observed(quote, usage, at, Evidence::default())
}

fn estimate_observed(
    quote: Option<&Quote>,
    usage: &Breakdown,
    at: Option<u64>,
    evidence: Evidence,
) -> Estimate {
    let Some(quote) = quote else {
        return price_units(Err(Gap::NoQuote), usage, evidence);
    };
    let rates = quote.tariff.rates(at, usage.totals.input_tokens);
    let mut result = price_units(rates, usage, evidence);
    if quote.observed_at.is_some() && at.and_then(|t| quote.fresh_at(t)) != Some(true) {
        result.gaps.insert(Gap::StaleQuote);
    }
    result
}

fn price_units(
    rates: Result<BTreeMap<RateUnit, ReportedRate>, Gap>,
    usage: &Breakdown,
    evidence: Evidence,
) -> Estimate {
    let mut result = Estimate::default();
    let rates = rates.unwrap_or_else(|gap| {
        result.gaps.insert(gap);
        BTreeMap::new()
    });
    let units = usage.disjoint(&rates, &mut result.gaps, evidence);
    let mut subtotal: Option<u64> = None;
    for (unit, quantity) in units {
        if quantity == 0 && !rates.contains_key(&unit) {
            continue;
        }
        let rate = match rates.get(&unit).or_else(|| {
            (unit == CacheWriteToken5m)
                .then(|| rates.get(&CacheWriteToken))
                .flatten()
        }) {
            Some(ReportedRate::Usd(raw)) => parse_pico(raw).ok_or(Gap::RatePrecision(unit)),
            Some(ReportedRate::Dynamic) => Err(Gap::DynamicRate(unit)),
            None => Err(Gap::MissingRate(unit)),
        };
        if let Err(gap) = rate {
            if quantity != 0 && !rates.is_empty() {
                result.gaps.insert(gap);
            }
        }
        let price = rate.ok();
        let amount = price.and_then(|p| p.checked_mul(quantity));
        if let Some(n) = amount {
            subtotal = n.checked_add(subtotal.unwrap_or(0));
            if subtotal.is_none() {
                result.gaps.insert(Gap::Overflow);
            }
        } else if price.is_some() {
            result.gaps.insert(Gap::Overflow);
        }
        result.lines.insert(
            unit,
            Line {
                quantity,
                unit_pico_usd: price,
                amount_pico_usd: amount,
            },
        );
    }
    if rates.is_empty() && result.gaps.is_empty() {
        result.gaps.insert(Gap::NoQuote);
    }
    if !result.gaps.contains(&Gap::Overflow) {
        result.subtotal_pico_usd = subtotal;
    }
    result
}

impl Breakdown {
    /// Build inclusive totals from six independent quantities. Use the
    /// counter fields directly for providers that already include details.
    pub fn from_disjoint_tokens(
        ordinary_input: u64,
        ordinary_output: u64,
        cache_read: u64,
        cache_write: u64,
        write_1h: u64,
        reasoning: u64,
    ) -> crate::Result<Self> {
        let overflow = || crate::Error::Limit("token count overflow");
        let writes = cache_write.checked_add(write_1h).ok_or_else(overflow)?;
        let input = ordinary_input
            .checked_add(cache_read)
            .and_then(|n| n.checked_add(writes))
            .ok_or_else(overflow)?;
        let output = ordinary_output
            .checked_add(reasoning)
            .ok_or_else(overflow)?;
        Ok(Self {
            totals: aw_agent_core::completion::Usage {
                input_tokens: Some(input),
                output_tokens: Some(output),
            },
            cache_read: Some(cache_read),
            cache_write: Some(writes),
            write_30m: Some(0),
            write_1h: Some(write_1h),
            write_12h: Some(0),
            reasoning: Some(reasoning),
            audio_input: Some(0),
            audio_output: Some(0),
            video_input: Some(0),
            image_tokens: Some(0),
            input_images: Some(0),
            web_searches: Some(0),
            ..Default::default()
        })
    }

    fn disjoint(
        &self,
        rates: &BTreeMap<RateUnit, ReportedRate>,
        gaps: &mut BTreeSet<Gap>,
        evidence: Evidence,
    ) -> BTreeMap<RateUnit, u64> {
        let mut units = BTreeMap::new();
        if rates.contains_key(&Request) {
            units.insert(Request, 1);
        }
        let priced = |unit| match rates.get(&unit) {
            None => false,
            Some(ReportedRate::Usd(raw)) => parse_pico(raw) != Some(0),
            Some(ReportedRate::Dynamic) => true,
        };
        if let Some(n) = self.web_searches {
            units.insert(WebSearch, n);
        } else if priced(WebSearch) {
            gaps.insert(Gap::MissingDetail(WebSearch));
        }
        // Per-image fees are distinct from tokens. Neither a flat fee nor
        // a separately priced token bucket is implied by sending an image.
        if rates.contains_key(&ImageInput) || !rates.contains_key(&ImageToken) {
            if let Some(n) = self.input_images {
                if n > 0 && priced(ImageInput) && priced(ImageToken) {
                    gaps.insert(Gap::AmbiguousOverlap);
                } else {
                    units.insert(ImageInput, n);
                }
            } else if priced(ImageInput) {
                gaps.insert(Gap::MissingDetail(ImageInput));
            }
        }
        let sent_image = self.input_images.is_some_and(|n| n > 0);
        let cached_audio = self.cached_audio.is_some_and(|n| n > 0);
        // A partial cache breakdown or fewer misses than prompt tokens
        // establishes a split, not the missing hit count or its price.
        let misses = self.cache_misses.zip(self.totals.input_tokens);
        let cached = self.cache_read.is_some_and(|n| n > 0)
            || evidence.other_cache_reads
            || cached_audio
            || self.cached_text.is_some_and(|n| n > 0)
            || misses.is_some_and(|(n, input)| n < input);
        let mut input = self.totals.input_tokens;
        let mut output = self.totals.output_tokens;
        if input.is_none() {
            gaps.insert(Gap::MissingInput);
        }
        if output.is_none() {
            gaps.insert(Gap::MissingOutput);
        }
        // Subtracting overlapping subsets as if disjoint can manufacture
        // an overrun. Check the known parent bounds independently below.
        let visual = self.video_input.map_or(self.sent_video, |n| n > 0)
            || self.image_tokens.map_or(sent_image, |n| n > 0);
        let has_audio = self
            .audio_input
            .map_or(self.sent_audio || cached_audio, |n| n > 0);
        let unsplit_audio = has_audio && self.cached_audio.is_none();
        let lifetimes = [
            (CacheWriteToken5m, self.write_5m),
            (CacheWriteToken30m, self.write_30m),
            (CacheWriteToken1h, self.write_1h),
            (CacheWriteToken12h, self.write_12h),
        ];
        let has_writes = self.cache_write.is_some_and(|n| n > 0)
            || lifetimes.iter().any(|(_, n)| n.is_some_and(|n| n > 0));
        // A write cannot overlap audio already included in cache reads.
        let may_write_audio = has_audio
            && self
                .audio_input
                .zip(self.cached_audio)
                .is_none_or(|(n, hits)| n > hits);
        // Text and separately counted audio can exhaust all reads. Only
        // unassigned reads could also include visual or unsplit audio tokens.
        let unassigned_reads = self.cache_read.map_or(cached, |reads| {
            self.cached_text
                .unwrap_or(0)
                .checked_add(self.cached_audio.unwrap_or(0))
                != Some(reads)
        });
        if (unassigned_reads && (visual || unsplit_audio))
            || (has_writes && (may_write_audio || visual))
        {
            gaps.insert(Gap::AmbiguousOverlap);
            input = None;
        }
        let mut take = |total: &mut Option<u64>, unit, count| {
            if let Some(n) = count {
                if let Some(t) = *total {
                    *total = t.checked_sub(n);
                    if total.is_none() {
                        gaps.insert(Gap::InconsistentCounters);
                    }
                }
                units.insert(unit, n);
            } else if (*total != Some(0) && rates.contains_key(&unit))
                || (unit == ImageToken && sent_image)
                || (unit == AudioInputToken && (self.sent_audio || cached_audio))
                || (unit == VideoInputToken && self.sent_video)
                || (unit == CacheReadToken && cached)
                || (unit == ReasoningToken
                    && evidence.saw_reasoning
                    && (evidence.additive_reasoning || total.is_some_and(|n| n > 0)))
            {
                // A missing subset hides the remainder. Missing additive thoughts
                // leave the independent candidate count intact.
                if unit != ReasoningToken || !evidence.additive_reasoning {
                    *total = None;
                }
                gaps.insert(Gap::MissingDetail(unit));
            }
        };
        take(&mut output, ReasoningToken, self.reasoning);
        take(&mut output, AudioOutputToken, self.audio_output);
        let mut writes = self.cache_write;
        let mut unknown_lifetime = false;
        for (unit, n) in lifetimes {
            if n.is_some() {
                take(&mut writes, unit, n);
            } else if rates.contains_key(&unit) {
                unknown_lifetime = true;
            }
        }
        // Subtract the parent write bucket once, not again for each TTL.
        take(&mut input, CacheWriteToken, self.cache_write);
        let mut reads = self.cache_read;
        let mut audio = self.audio_input;
        if let Some(n) = self.cached_audio {
            take(&mut reads, CachedAudioInputToken, Some(n));
            audio = audio.and_then(|a| a.checked_sub(n));
        }
        take(&mut input, CacheReadToken, self.cache_read);
        take(&mut input, AudioInputToken, audio);
        take(&mut input, VideoInputToken, self.video_input);
        take(&mut input, ImageToken, self.image_tokens);
        if let Some(n) = reads {
            units.insert(CacheReadToken, n);
        }
        if let Some(n) = writes {
            if n != 0 && unknown_lifetime {
                units.remove(&CacheWriteToken);
                gaps.insert(Gap::UnknownWriteLifetime);
            } else {
                units.insert(CacheWriteToken, n);
            }
        } else if self.cache_write.is_none()
            && self.totals.input_tokens != Some(0)
            && (unknown_lifetime || lifetimes.iter().any(|(_, n)| n.is_some()))
        {
            // A lifetime count is not the total, even on a card without a write rate.
            input = None;
            gaps.insert(Gap::MissingDetail(CacheWriteToken));
        }
        if self.invalid_details(None) {
            gaps.insert(Gap::InconsistentCounters);
        }
        // Either cache rate needs the uncached audio quantity. A missing
        // generic read count already has its own gap above.
        let audio_cache_rate = rates.contains_key(&CachedAudioInputToken);
        if unsplit_audio
            && self.cache_read.is_none()
            && self.totals.input_tokens != Some(0)
            && misses.is_none_or(|(n, input)| n != input)
            && (audio_cache_rate || rates.contains_key(&CacheReadToken))
        {
            input = None;
            units.remove(&AudioInputToken);
            if audio_cache_rate {
                gaps.insert(Gap::MissingDetail(CachedAudioInputToken));
            }
        }
        if let Some(n) = input {
            units.insert(InputToken, n);
        }
        if let Some(n) = output {
            units.insert(OutputToken, n);
        }
        let inconsistent = gaps.contains(&Gap::InconsistentCounters);
        if inconsistent || gaps.contains(&Gap::AmbiguousOverlap) {
            // Cache overlap obscures tokens, not the number of images sent.
            // Competing image rates already excluded the flat fee above.
            let flat = !inconsistent && sent_image && rates.contains_key(&ImageInput);
            units.retain(|unit, _| {
                matches!(unit, Request | WebSearch) || (*unit == ImageInput && flat)
            });
        } else if gaps.contains(&Gap::MissingDetail(CacheWriteToken)) {
            // Positive input media outside known reads could still be writes.
            // Keep the reads, explicit zeros, output and independent fees.
            units.retain(|unit, n| {
                *n == 0 || !matches!(unit, AudioInputToken | VideoInputToken | ImageToken)
            });
        }
        units
    }
}
