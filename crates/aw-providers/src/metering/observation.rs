//! Cumulative provider counters. Details are subsets of the corresponding
//! totals, not additional tokens. None never means a confirmed zero.
use super::{Charge, Currency};
use aw_agent_core::completion::Usage;
use serde::{Deserialize, Serialize};
use serde_json::{value::RawValue, Value};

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

#[derive(Clone, Debug, Default, Serialize)]
pub struct Observation {
    pub usage: Breakdown,
    pub reported_model: Option<String>,
    pub provider: Option<String>,
    pub service_tier: Option<String>,
    pub byok: Option<bool>,
    pub reported_charge: Option<Charge>,
    pub invalid_usage: bool,
    pub conflicting_route: bool,
    pub invalid_charge: bool,
    pub additional_work: bool,
    #[serde(skip)]
    pub(crate) router: bool,
    // Cross-checks only, never additional billable quantities.
    #[serde(skip)]
    pub(super) reported_total: Option<u64>,
    #[serde(skip)]
    pub(super) executed_tools: Option<u64>,
    #[serde(skip)]
    pub(super) gemini: Option<GeminiChecks>,
}

// Only the counters not already retained in Breakdown. Text details are
// partial, not a substitute for the ordinary remainder used for pricing.
#[derive(Clone, Debug, Default)]
pub(super) struct GeminiChecks {
    prompt_text: Option<u64>,
    candidate_text: Option<u64>,
    tool_tokens: Option<u64>,
    // Lower bounds only. No provider-supplied labels or tool payloads.
    tool_details: [u64; TOOL_MODALITIES.len()],
}

const TOOL_MODALITIES: [&str; 5] = ["TEXT", "AUDIO", "VIDEO", "IMAGE", "DOCUMENT"];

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

fn invalid_counts(usage: &Value, input: &str, output: &str) -> bool {
    (!usage.is_null() && !usage.is_object())
        || [&usage[input], &usage[output]]
            .iter()
            .any(|n| !n.is_null() && !n.is_u64())
}

fn invalid_parts(total: Option<u64>, parts: &[Option<u64>], complete: bool) -> bool {
    let remaining = parts
        .iter()
        .flatten()
        .copied()
        .try_fold(total.unwrap_or(u64::MAX), u64::checked_sub);
    remaining.is_none() || (complete && total.is_some() && remaining != Some(0))
}

fn invalid_sum(total: Option<u64>, a: Option<u64>, b: Option<u64>) -> bool {
    invalid_parts(total, &[a, b], a.is_some() && b.is_some())
}

impl Breakdown {
    fn invalid_prompt(&self, text: Option<u64>) -> bool {
        let input = self.totals.input_tokens;
        // A cached count is a lower bound if its prompt modality is absent.
        // Only the known uncached portion is disjoint from the read total.
        let uncached = |total: Option<u64>, cached| {
            total.zip(cached).and_then(|(n, hits)| n.checked_sub(hits))
        };
        invalid_parts(
            input,
            &[
                text.or(self.cached_text),
                self.audio_input.or(self.cached_audio),
                self.video_input,
                self.image_tokens,
            ],
            false,
        ) || invalid_parts(
            self.cache_read.or(input),
            &[self.cached_text, self.cached_audio],
            false,
        ) || invalid_parts(text, &[self.cached_text], false)
            || invalid_parts(self.audio_input, &[self.cached_audio], false)
            || invalid_parts(
                input,
                &[
                    self.cache_read,
                    uncached(text, self.cached_text),
                    uncached(self.audio_input, self.cached_audio),
                ],
                false,
            )
    }

    pub(super) fn invalid_details(&self, prompt_text: Option<u64>) -> bool {
        let input = self.totals.input_tokens;
        // Reads and writes are disjoint even before the write total arrives.
        let write_bound = self.cache_write.unwrap_or_else(|| {
            input
                .unwrap_or(u64::MAX)
                .saturating_sub(self.cache_read.unwrap_or(0))
        });
        self.invalid_prompt(prompt_text)
            || invalid_parts(
                self.totals.output_tokens,
                &[self.reasoning, self.audio_output],
                false,
            )
            || invalid_parts(input, &[self.cache_read, self.cache_write], false)
            || invalid_parts(
                Some(write_bound),
                &[self.write_5m, self.write_30m, self.write_1h, self.write_12h],
                false,
            )
            || invalid_sum(input, self.cache_read, self.cache_misses)
    }
}

impl Observation {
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

    // Compare cumulative components at publication, not midway through a split update.
    pub(super) fn check_totals(&mut self) {
        let b = &self.usage;
        let input = b.totals.input_tokens;
        let output = b.totals.output_tokens;
        self.invalid_usage |= b.invalid_details(self.gemini.as_ref().and_then(|g| g.prompt_text));
        let Some(g) = &self.gemini else {
            self.invalid_usage |= invalid_sum(self.reported_total, input, output);
            self.additional_work |= self
                .executed_tools
                .is_some_and(|n| n > b.web_searches.unwrap_or(0));
            return;
        };

        // Tool details without a tool count, like thoughts without
        // candidates, establish a lower bound rather than an exact sum.
        let Some(minimum) = g.tool_details.into_iter().try_fold(0, u64::checked_add) else {
            self.invalid_usage = true;
            return;
        };
        self.additional_work |= minimum > 0 || g.tool_tokens.is_some_and(|n| n > 0);
        let partial_tools = minimum > 0 && g.tool_tokens.is_none();
        let tools = g.tool_tokens.or(partial_tools.then_some(minimum));
        self.invalid_usage |= g.tool_tokens.is_some_and(|n| n < minimum);
        self.invalid_usage |= invalid_parts(
            self.reported_total,
            &[input, output.or(b.reasoning), tools],
            input.is_some() && output.is_some() && !partial_tools,
        ) || invalid_parts(
            output,
            &[g.candidate_text, b.audio_output, b.reasoning],
            false,
        );
    }

    pub(crate) fn openai(&mut self, root: &Value, data: &str, responses: bool) {
        self.route(root);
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
        *invalid |= cached.zip(hits).is_some_and(|(a, b)| a != b)
            || invalid_sum(total, prompt, completion)
            || frame.invalid_details(None);
        let tools = &u["server_tool_use_details"];
        *invalid |= !tools.is_null() && !tools.is_object();
        counter(&mut b.web_searches, &tools["web_search_requests"], invalid);
        if self.router {
            if let Some(byok) = u["is_byok"].as_bool() {
                self.conflicting_route |= self.byok.is_some_and(|old| old != byok);
                self.byok = Some(byok);
            } else if !u["is_byok"].is_null() {
                self.conflicting_route = true;
            }
            counter(
                &mut self.executed_tools,
                &tools["tool_calls_executed"],
                invalid,
            );
            self.additional_work |= !u["deferred_tools_details"].is_null()
                || !u["cost_details"]["server_tool_cost"].is_null();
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

    pub(crate) fn messages(&mut self, message: &Value, totals: &Usage) {
        self.route(message);
        let u = &message["usage"];
        self.invalid_usage |= invalid_counts(u, "input_tokens", "output_tokens");
        let b = &mut self.usage;
        b.totals.clone_from(totals);
        let invalid = &mut self.invalid_usage;
        counter(&mut b.cache_read, &u["cache_read_input_tokens"], invalid);
        let writes = counter(
            &mut b.cache_write,
            &u["cache_creation_input_tokens"],
            invalid,
        );
        let ttl = &u["cache_creation"];
        *invalid |= !ttl.is_null() && !ttl.is_object();
        let five = counter(&mut b.write_5m, &ttl["ephemeral_5m_input_tokens"], invalid);
        let hour = counter(&mut b.write_1h, &ttl["ephemeral_1h_input_tokens"], invalid);
        // Messages input_tokens excludes cache work, so only writes bound these.
        *invalid |= invalid_parts(writes, &[five, hour], false);
        counter(
            &mut b.web_searches,
            &u["server_tool_use"]["web_search_requests"],
            invalid,
        );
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
        *invalid |= invalid_counts(u, "promptTokenCount", "candidatesTokenCount");
        let prompt = u["promptTokenCount"].as_u64();
        let candidates = u["candidatesTokenCount"].as_u64();
        let cached = counter(&mut b.cache_read, &u["cachedContentTokenCount"], invalid);
        let thoughts = counter(&mut b.reasoning, &u["thoughtsTokenCount"], invalid);
        let tools = counter(&mut g.tool_tokens, &u["toolUsePromptTokenCount"], invalid);
        let total = counter(&mut self.reported_total, &u["totalTokenCount"], invalid);
        // Compare only co-reported values here. A later frame may supply
        // thoughts or tool work, but cannot excuse a same-frame overrun.
        let parts = [prompt, candidates, thoughts, tools];
        *invalid |= invalid_parts(total, &parts, parts.iter().all(Option::is_some));
        let mut text = None;
        let mut frame = Breakdown {
            totals: Usage {
                input_tokens: prompt,
                ..Default::default()
            },
            cache_read: cached,
            ..Default::default()
        };
        for (key, limit) in [
            ("promptTokensDetails", prompt),
            ("cacheTokensDetails", cached),
            ("candidatesTokensDetails", candidates),
            ("toolUsePromptTokensDetails", tools),
        ] {
            let Some(list) = u[key].as_array() else {
                self.invalid_usage |= !u[key].is_null();
                continue;
            };
            // A partial breakdown need not exhaust its parent.
            let mut remaining = limit.unwrap_or(u64::MAX);
            let mut seen = std::collections::BTreeSet::new();
            for detail in list {
                let (Some(kind), Some(n)) =
                    (detail["modality"].as_str(), detail["tokenCount"].as_u64())
                else {
                    self.invalid_usage = true;
                    continue;
                };
                self.invalid_usage |= !seen.insert(kind) || n > remaining;
                remaining = remaining.saturating_sub(n);
                match (key, kind) {
                    ("promptTokensDetails", "TEXT") => text = Some(n),
                    ("promptTokensDetails", "AUDIO") => frame.audio_input = Some(n),
                    ("promptTokensDetails", "VIDEO") => frame.video_input = Some(n),
                    ("promptTokensDetails", "IMAGE") => frame.image_tokens = Some(n),
                    ("cacheTokensDetails", "TEXT") => frame.cached_text = Some(n),
                    ("cacheTokensDetails", "AUDIO") => frame.cached_audio = Some(n),
                    ("candidatesTokensDetails", "TEXT") => g.candidate_text = Some(n),
                    ("candidatesTokensDetails", "AUDIO") => b.audio_output = Some(n),
                    ("toolUsePromptTokensDetails", _) => {
                        if let Some(i) = TOOL_MODALITIES.iter().position(|&m| m == kind) {
                            g.tool_details[i] = n;
                        } else {
                            self.additional_work |= n != 0;
                        }
                    }
                    _ => self.additional_work |= n != 0,
                }
            }
        }
        self.invalid_usage |= frame.invalid_prompt(text);
        g.prompt_text = text.or(g.prompt_text);
        b.audio_input = frame.audio_input.or(b.audio_input);
        b.video_input = frame.video_input.or(b.video_input);
        b.image_tokens = frame.image_tokens.or(b.image_tokens);
        b.cached_text = frame.cached_text.or(b.cached_text);
        b.cached_audio = frame.cached_audio.or(b.cached_audio);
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
