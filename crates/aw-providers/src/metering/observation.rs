//! Cumulative provider counters. Details are subsets of the corresponding
//! totals, not additional tokens. None never means a confirmed zero.
use super::{Charge, Currency, Outcome};
use aw_agent_core::completion::Usage;
use serde::{Deserialize, Serialize};
use serde_json::{value::RawValue, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Breakdown {
    pub totals: Usage,
    pub cache_read: Option<u64>,
    /// Evidence for a cache split, never additional billable units.
    #[serde(skip)]
    pub cache_misses: Option<u64>,
    /// Partial text detail, not a substitute for the inclusive cache count.
    #[serde(skip)]
    pub cached_text: Option<u64>,
    pub cache_write: Option<u64>,
    pub write_5m: Option<u64>,
    pub write_30m: Option<u64>,
    pub write_1h: Option<u64>,
    pub write_12h: Option<u64>,
    pub reasoning: Option<u64>,
    pub audio_input: Option<u64>,
    pub audio_output: Option<u64>,
    pub cached_audio: Option<u64>,
    pub video_input: Option<u64>,
    /// Input parts counted at dispatch, independent of the provider's token counts.
    pub input_images: Option<u64>,
    /// Local dispatch evidence, not provider counters or billable quantities.
    #[serde(skip)]
    pub sent_audio: bool,
    #[serde(skip)]
    pub sent_video: bool,
    pub image_tokens: Option<u64>,
    pub web_searches: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Observation {
    pub usage: Breakdown,
    pub reported_model: Option<String>,
    pub provider: Option<String>,
    pub service_tier: Option<String>,
    pub byok: Option<bool>,
    pub reported_charge: Option<Charge>,
    pub invalid_usage: bool,
    #[serde(skip)]
    pub(crate) token_overrun: bool,
    pub conflicting_route: bool,
    pub invalid_charge: bool,
    pub additional_work: bool,
    #[serde(skip)]
    pub(crate) router: bool,
    /// Nonempty reasoning text, not a token count or a continuation.
    #[serde(skip)]
    pub(crate) saw_reasoning: bool,
    // Cross-checks only, never additional billable quantities.
    #[serde(skip)]
    pub(super) reported_total: Option<u64>,
    #[serde(skip)]
    pub(super) message_input: Option<u64>,
    #[serde(skip)]
    pub(super) executed_tools: Option<u64>,
    #[serde(skip)]
    pub(super) gemini: Option<Box<GeminiChecks>>,
}

// Numeric lower bounds only. A partial list replaces the modalities it
// reports, not its siblings. Never retain provider-supplied labels.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Modalities {
    text: Option<u64>,
    audio: Option<u64>,
    video: Option<u64>,
    image: Option<u64>,
    document: Option<u64>,
    other: Option<u64>,
    // No stored labels to match against later zeros. Only the latest
    // aggregate bounds the count, but the evidence of work survives.
    saw_other_work: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct GeminiChecks {
    prompt: Modalities,
    cache: Modalities,
    other: PromptBounds,
    candidates: Modalities,
    tools: Modalities,
    candidate_tokens: Option<u64>,
    tool_tokens: Option<u64>,
}

fn label(field: &mut Option<String>, value: &Value, conflict: &mut bool) {
    if value.is_null() {
        return;
    }
    let Some(s) = value
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))
    else {
        *conflict = true;
        return;
    };
    match field {
        Some(old) => *conflict |= old != s,
        None => *field = Some(s.to_owned()),
    }
}

// Retain the latest count, return only the value present in this frame.
fn counter(field: &mut Option<u64>, value: &Value, invalid: &mut bool) -> Option<u64> {
    let count = value.as_u64();
    if count.is_some() {
        *field = count;
    } else if !value.is_null() {
        *invalid = true;
    }
    count
}

fn remainder(total: Option<u64>, parts: &[Option<u64>]) -> Option<u64> {
    parts
        .iter()
        .flatten()
        .copied()
        .try_fold(total.unwrap_or(u64::MAX), u64::checked_sub)
}

fn invalid_parts(total: Option<u64>, parts: &[Option<u64>], complete: bool) -> bool {
    let remaining = remainder(total, parts);
    remaining.is_none() || (complete && total.is_some() && remaining != Some(0))
}

// A missing parent can still be bounded by the total minus disjoint
// work. The remainder is never a reported or billable quantity.
fn prompt_bound(
    total: Option<u64>,
    input: Option<u64>,
    non_prompt: &[Option<u64>],
    complete: bool,
) -> Option<u64> {
    let room = remainder(total, non_prompt)?;
    match input {
        Some(n) if n > room || (complete && total.is_some() && n != room) => None,
        _ => Some(input.unwrap_or(room)),
    }
}

// Cache-only details also occupy prompt space. Only a matching pair
// establishes uncached work; a missing cached count is not a zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PromptBounds {
    minimum: u64,
    uncached: u64,
}

impl PromptBounds {
    fn include(&mut self, sent: Option<u64>, cached: Option<u64>) -> Option<()> {
        self.minimum = self.minimum.checked_add(sent.or(cached).unwrap_or(0))?;
        if let Some((sent, cached)) = sent.zip(cached) {
            self.uncached += sent.checked_sub(cached)?;
        }
        Some(())
    }
}

impl Modalities {
    // Borrow unknown labels for this frame only. Keep numeric bounds for delivery.
    fn observe<'a>(
        &mut self,
        details: &'a Value,
        invalid: &mut bool,
    ) -> (Self, BTreeMap<&'a str, u64>) {
        let mut frame = Self::default();
        let mut unknown = BTreeMap::new();
        let Some(list) = details.as_array() else {
            *invalid |= !details.is_null();
            return (frame, unknown);
        };
        for detail in list {
            let (Some(kind), Some(n)) =
                (detail["modality"].as_str(), detail["tokenCount"].as_u64())
            else {
                *invalid = true;
                continue;
            };
            let (now, latest) = match kind {
                "TEXT" => (&mut frame.text, &mut self.text),
                "AUDIO" => (&mut frame.audio, &mut self.audio),
                "VIDEO" => (&mut frame.video, &mut self.video),
                "IMAGE" => (&mut frame.image, &mut self.image),
                "DOCUMENT" => (&mut frame.document, &mut self.document),
                _ => {
                    *invalid |= unknown.insert(kind, n).is_some();
                    frame.other = frame.other.unwrap_or(0).checked_add(n);
                    *invalid |= frame.other.is_none();
                    self.other = frame.other;
                    self.saw_other_work |= n != 0;
                    continue;
                }
            };
            *invalid |= now.replace(n).is_some();
            *latest = Some(n);
        }
        (frame, unknown)
    }

    fn known(&self) -> [Option<u64>; 5] {
        [self.text, self.audio, self.video, self.image, self.document]
    }

    fn beyond_text_and_audio(&self) -> bool {
        self.saw_other_work
            || [self.video, self.image, self.document]
                .into_iter()
                .flatten()
                .any(|n| n > 0)
    }

    fn minimum(&self) -> Option<u64> {
        self.known()
            .into_iter()
            .flatten()
            .try_fold(self.other.unwrap_or(0), u64::checked_add)
    }

    fn invalid_prompt(
        &self,
        input: u64,
        reads: Option<u64>,
        misses: Option<u64>,
        cache: &Self,
        mut bounds: PromptBounds,
    ) -> bool {
        let Some(hits) = cache.minimum() else {
            return true;
        };
        for (sent, cached) in self.known().into_iter().zip(cache.known()) {
            if bounds.include(sent, cached).is_none() {
                return true;
            }
        }
        bounds.minimum > input
            || hits > reads.unwrap_or(input)
            || reads.unwrap_or(hits) > input - bounds.uncached
            || misses.is_some_and(|n| bounds.uncached > n)
    }
}

impl Breakdown {
    fn observe_searches(&mut self, tools: &Value, invalid: &mut bool) {
        *invalid |= !tools.is_null() && !tools.is_object();
        counter(
            &mut self.web_searches,
            &tools["web_search_requests"],
            invalid,
        );
    }

    pub(super) fn invalid_details(&self, total: Option<u64>) -> bool {
        let details = [self.reasoning, self.audio_output];
        let output = self.totals.output_tokens;
        let input = self.totals.input_tokens;
        let parts = if output.is_some() {
            [output, None]
        } else {
            details
        };
        let Some(bound) = prompt_bound(total, input, &parts, output.is_some()) else {
            return true;
        };
        let prompt = Modalities {
            audio: self.audio_input,
            video: self.video_input,
            image: self.image_tokens,
            ..Default::default()
        };
        let cache = Modalities {
            text: self.cached_text,
            audio: self.cached_audio,
            ..Default::default()
        };
        // Writes fit in misses. Even a partial read count reduces the room for them.
        let reads = self.cache_read.or_else(|| cache.minimum());
        let write_limit = self
            .cache_misses
            .unwrap_or_else(|| bound.saturating_sub(reads.unwrap_or(0)));
        // An exhaustive cache split also bounds media, even without a
        // prompt count. It never supplies a quantity for pricing.
        let media_bound = match (self.cache_read, self.cache_misses) {
            (Some(hits), Some(misses)) => hits.checked_add(misses),
            _ => Some(bound),
        };
        let exact = input.is_some() || (total.is_some() && output.is_some());
        invalid_parts(output, &details, false)
            || media_bound.is_none_or(|n| {
                prompt.invalid_prompt(
                    n,
                    self.cache_read,
                    self.cache_misses,
                    &cache,
                    PromptBounds::default(),
                )
            })
            || self.cache_write.is_some_and(|n| n > write_limit)
            || invalid_parts(
                Some(self.cache_write.unwrap_or(write_limit)),
                &[self.write_5m, self.write_30m, self.write_1h, self.write_12h],
                false,
            )
            || invalid_parts(
                Some(bound),
                &[reads, self.cache_misses],
                exact && self.cache_read.is_some() && self.cache_misses.is_some(),
            )
    }
}

impl GeminiChecks {
    fn invalid(
        &self,
        total: Option<u64>,
        input: Option<u64>,
        reads: Option<u64>,
        thoughts: Option<u64>,
        settled: bool,
    ) -> bool {
        let (Some(candidates), Some(tools)) = (self.candidates.minimum(), self.tools.minimum())
        else {
            return true;
        };
        if self.candidate_tokens.is_some_and(|n| n < candidates)
            || self.tool_tokens.is_some_and(|n| n < tools)
        {
            return true;
        }
        // Missing counters with evidence of work are still unknown at EOF.
        let complete = self.candidate_tokens.is_some()
            && (settled || thoughts.is_some())
            && (self.tool_tokens.is_some()
                || (settled && tools == 0 && !self.tools.saw_other_work));
        let parts = [
            Some(self.candidate_tokens.unwrap_or(candidates)),
            thoughts,
            Some(self.tool_tokens.unwrap_or(tools)),
        ];
        prompt_bound(total, input, &parts, complete).is_none_or(|bound| {
            self.prompt
                .invalid_prompt(bound, reads, None, &self.cache, self.other)
        })
    }
}

impl Observation {
    /// Provider-reported inclusive total, if present. Not an additional
    /// billable quantity, an estimate, or proof of settlement.
    pub fn reported_total(&self) -> Option<u64> {
        self.reported_total
    }

    fn route(&mut self, value: &Value) {
        label(
            &mut self.reported_model,
            &value["model"],
            &mut self.conflicting_route,
        );
        label(
            &mut self.provider,
            &value["provider"],
            &mut self.conflicting_route,
        );
        label(
            &mut self.service_tier,
            &value["service_tier"],
            &mut self.conflicting_route,
        );
    }

    // Cached text and audio already have their own Breakdown fields.
    pub(super) fn has_other_cache_reads(&self) -> bool {
        self.gemini
            .as_ref()
            .is_some_and(|g| g.cache.beyond_text_and_audio())
    }

    // Compare cumulative components at publication, not midway through a split update.
    pub(crate) fn check_totals(&mut self, outcome: Outcome) {
        let b = &self.usage;
        let Some(g) = &self.gemini else {
            self.invalid_usage |= b.invalid_details(self.reported_total);
            // Even when the inclusive Messages total is unknown, its disjoint
            // ordinary input, reads and write lifetimes must fit in u64.
            if self.message_input.is_some() {
                self.invalid_usage |= invalid_parts(
                    None,
                    &[self.message_input, b.cache_read, b.write_5m, b.write_1h],
                    false,
                );
            }
            self.additional_work |= self
                .executed_tools
                .is_some_and(|n| n > b.web_searches.unwrap_or(0));
            return;
        };

        self.additional_work |= g.prompt.saw_other_work
            || g.prompt.document.is_some_and(|n| n > 0)
            || self.has_other_cache_reads()
            || g.candidates.beyond_text_and_audio()
            || g.tools.saw_other_work
            || g.tools.minimum() != Some(0)
            || g.tool_tokens.is_some_and(|n| n > 0);
        self.invalid_usage |= g.invalid(
            self.reported_total,
            b.totals.input_tokens,
            b.cache_read,
            b.reasoning,
            outcome == Outcome::Terminal && (!self.saw_reasoning || b.reasoning.is_some()),
        );
    }

    // Only for a single, terminal Chat report. `openai` already checked the
    // co-reported cache, reasoning, audio and other inclusive detail bounds.
    pub(crate) fn require_chat_usage(&mut self, usage: &Value) -> crate::Result<()> {
        let (Some(input), Some(output), Some(total)) = (
            usage["prompt_tokens"].as_u64(),
            usage["completion_tokens"].as_u64(),
            usage["total_tokens"].as_u64(),
        ) else {
            return Err(crate::Error::Protocol("missing Chat token counts"));
        };
        self.invalid_usage |= input.checked_add(output) != Some(total)
            || !usage["input_tokens"].is_null()
            || !usage["output_tokens"].is_null()
            || !usage["input_tokens_details"].is_null()
            || !usage["output_tokens_details"].is_null();
        for (details, bound) in [
            (&usage["prompt_tokens_details"], input),
            (&usage["completion_tokens_details"], output),
        ] {
            if let Some(fields) = details.as_object() {
                self.invalid_usage |= fields.iter().any(|(key, value)| {
                    key.ends_with("_tokens") && value.as_u64().is_none_or(|n| n > bound)
                });
            }
        }
        let details = &usage["completion_tokens_details"];
        self.invalid_usage |= invalid_parts(
            Some(output),
            &[
                self.usage.reasoning,
                self.usage.audio_output,
                details["accepted_prediction_tokens"].as_u64(),
                details["rejected_prediction_tokens"].as_u64(),
            ],
            false,
        );
        if self.invalid_usage || self.invalid_charge {
            return Err(crate::Error::Protocol("invalid Chat usage report"));
        }
        Ok(())
    }

    // Route and charge conflicts are independent of token report acceptance.
    pub(crate) fn openai_metadata(&mut self, root: &Value, data: &str, responses: bool) {
        self.route(root);
        if self.router {
            let u = &root["usage"];
            if let Some(byok) = u["is_byok"].as_bool() {
                self.conflicting_route |= self.byok.is_some_and(|old| old != byok);
                self.byok = Some(byok);
            } else if !u["is_byok"].is_null() {
                self.conflicting_route = true;
            }
            if !u["cost"].is_null() {
                match exact_cost(data, responses, &u["cost"]) {
                    Some(charge) if self.reported_charge.is_none_or(|old| old == charge) => {
                        self.reported_charge = Some(charge)
                    }
                    _ => self.invalid_charge = true,
                }
            }
        }
    }

    pub(crate) fn openai(&mut self, root: &Value, data: &str, responses: bool) {
        self.openai_metadata(root, data, responses);
        let u = &root["usage"];
        if u.is_null() {
            return;
        }
        let (input, output) = if responses {
            ("input_tokens", "output_tokens")
        } else {
            ("prompt_tokens", "completion_tokens")
        };
        let (i, o) = if responses {
            (&u["input_tokens_details"], &u["output_tokens_details"])
        } else {
            (&u["prompt_tokens_details"], &u["completion_tokens_details"])
        };
        let b = &mut self.usage;
        self.invalid_usage |=
            !u.is_object() || [i, o].iter().any(|v| !v.is_null() && !v.is_object());
        let invalid = &mut self.invalid_usage;
        let prompt = counter(&mut b.totals.input_tokens, &u[input], invalid);
        let completion = counter(&mut b.totals.output_tokens, &u[output], invalid);
        let cached = counter(&mut b.cache_read, &i["cached_tokens"], invalid);
        let hits = counter(&mut b.cache_read, &u["prompt_cache_hit_tokens"], invalid);
        let total = counter(&mut self.reported_total, &u["total_tokens"], invalid);
        let misses = counter(&mut b.cache_misses, &u["prompt_cache_miss_tokens"], invalid);
        let ttl = &i["cache_write_tokens_details"];
        *invalid |= !ttl.is_null() && !ttl.is_object();
        // Keep only co-reported counts here. Combining a revised subset with
        // an earlier parent would reject a valid split update.
        let frame = Breakdown {
            totals: Usage {
                input_tokens: prompt,
                output_tokens: completion,
            },
            cache_read: hits.or(cached),
            cache_misses: misses,
            cache_write: counter(&mut b.cache_write, &i["cache_write_tokens"], invalid),
            write_5m: counter(&mut b.write_5m, &ttl["ttl_5m_tokens"], invalid),
            write_30m: counter(&mut b.write_30m, &ttl["ttl_30m_tokens"], invalid),
            write_1h: counter(&mut b.write_1h, &ttl["ttl_1h_tokens"], invalid),
            write_12h: counter(&mut b.write_12h, &ttl["ttl_12h_tokens"], invalid),
            reasoning: counter(&mut b.reasoning, &o["reasoning_tokens"], invalid),
            audio_input: counter(&mut b.audio_input, &i["audio_tokens"], invalid),
            audio_output: counter(&mut b.audio_output, &o["audio_tokens"], invalid),
            video_input: counter(&mut b.video_input, &i["video_tokens"], invalid),
            image_tokens: counter(&mut b.image_tokens, &i["image_tokens"], invalid),
            ..Default::default()
        };
        *invalid |= cached.zip(hits).is_some_and(|(a, b)| a != b) || frame.invalid_details(total);
        let tools = &u["server_tool_use_details"];
        b.observe_searches(tools, invalid);
        if self.router {
            counter(
                &mut self.executed_tools,
                &tools["tool_calls_executed"],
                invalid,
            );
            self.additional_work |= !u["deferred_tools_details"].is_null()
                || !u["cost_details"]["server_tool_cost"].is_null();
        }
    }

    pub(crate) fn messages(&mut self, message: &Value, totals: &Usage) {
        self.route(message);
        let u = &message["usage"];
        self.invalid_usage |= (!u.is_null() && !u.is_object())
            || (!u["output_tokens"].is_null() && !u["output_tokens"].is_u64());
        let b = &mut self.usage;
        b.totals.clone_from(totals);
        let invalid = &mut self.invalid_usage;
        let ordinary = counter(&mut self.message_input, &u["input_tokens"], invalid);
        let reads = counter(&mut b.cache_read, &u["cache_read_input_tokens"], invalid);
        let writes = counter(
            &mut b.cache_write,
            &u["cache_creation_input_tokens"],
            invalid,
        );
        let ttl = &u["cache_creation"];
        *invalid |= !ttl.is_null() && !ttl.is_object();
        let [five, hour] = crate::provider::decode::message_write_ttls(ttl);
        let five = counter(&mut b.write_5m, five, invalid);
        let hour = counter(&mut b.write_1h, hour, invalid);
        // Reads and writes are disjoint even without ordinary input.
        // Lifetimes are part of writes, not another input charge.
        *invalid |= invalid_parts(writes, &[five, hour], false)
            || invalid_parts(None, &[ordinary, reads, writes], false)
            || invalid_parts(None, &[ordinary, reads, five, hour], false);
        b.observe_searches(&u["server_tool_use"], invalid);
        label(
            &mut self.service_tier,
            &u["service_tier"],
            &mut self.conflicting_route,
        );
    }

    pub(crate) fn gemini(&mut self, value: &Value, totals: &Usage) {
        label(
            &mut self.reported_model,
            &value["modelVersion"],
            &mut self.conflicting_route,
        );
        let u = &value["usageMetadata"];
        let b = &mut self.usage;
        b.totals.clone_from(totals);
        if u.is_null() {
            return;
        }
        let g = self.gemini.get_or_insert_default();
        let invalid = &mut self.invalid_usage;
        let prompt = u["promptTokenCount"].as_u64();
        *invalid |= !u.is_object() || (!u["promptTokenCount"].is_null() && prompt.is_none());
        let cached = counter(&mut b.cache_read, &u["cachedContentTokenCount"], invalid);
        let thoughts = counter(&mut b.reasoning, &u["thoughtsTokenCount"], invalid);
        let total = counter(&mut self.reported_total, &u["totalTokenCount"], invalid);
        let (sent, inputs) = g.prompt.observe(&u["promptTokensDetails"], invalid);
        let (cache, mut hits) = g.cache.observe(&u["cacheTokensDetails"], invalid);
        let mut other = PromptBounds::default();
        for (kind, n) in inputs {
            *invalid |= other.include(Some(n), hits.remove(kind)).is_none();
        }
        for n in hits.into_values() {
            *invalid |= other.include(None, Some(n)).is_none();
        }
        // Keep the numeric bounds for late parent counts. Revising only
        // one list loses the pairing; its labels cannot cross frames.
        g.other = match (sent.other, cache.other) {
            (None, None) => g.other,
            (Some(_), Some(_)) => other,
            _ => PromptBounds {
                minimum: g.prompt.other.max(g.cache.other).unwrap_or(0),
                uncached: 0,
            },
        };
        let frame = GeminiChecks {
            other,
            candidate_tokens: counter(&mut g.candidate_tokens, &u["candidatesTokenCount"], invalid),
            tool_tokens: counter(&mut g.tool_tokens, &u["toolUsePromptTokenCount"], invalid),
            prompt: sent,
            cache,
            candidates: g
                .candidates
                .observe(&u["candidatesTokensDetails"], invalid)
                .0,
            tools: g.tools.observe(&u["toolUsePromptTokensDetails"], invalid).0,
        };
        *invalid |= frame.invalid(total, prompt, cached, thoughts, false);
        b.audio_input = g.prompt.audio;
        b.video_input = g.prompt.video;
        b.image_tokens = g.prompt.image;
        b.cached_text = g.cache.text;
        b.cached_audio = g.cache.audio;
        b.audio_output = g.candidates.audio;
    }

    pub(crate) fn ollama(&mut self, root: &Value, totals: &Usage) {
        self.route(root);
        self.usage.totals.clone_from(totals);
    }
}

// serde_json::Value may round JSON numbers. Read only the original charge
// lexeme, never cost_details (upstream components are not another bill).
fn exact_cost(data: &str, responses: bool, cost: &Value) -> Option<Charge> {
    #[derive(Deserialize)]
    struct Cost<'a> {
        #[serde(borrow)]
        cost: &'a RawValue,
    }
    #[derive(Deserialize)]
    struct Message<'a> {
        #[serde(borrow)]
        usage: Cost<'a>,
    }
    #[derive(Deserialize)]
    struct Event<'a> {
        #[serde(borrow)]
        response: Message<'a>,
    }
    let decimal = if let Some(s) = cost.as_str() {
        s
    } else if responses {
        serde_json::from_str::<Event>(data)
            .ok()?
            .response
            .usage
            .cost
            .get()
    } else {
        serde_json::from_str::<Message>(data).ok()?.usage.cost.get()
    };
    Charge::parse(Currency::OpenRouterCredits, decimal).ok()
}

impl Observation {
    /// A configured ceiling was exceeded, even if the response later failed.
    pub fn token_overrun(&self) -> bool {
        self.token_overrun
    }
}
