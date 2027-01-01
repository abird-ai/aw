//! Single-report Chat evidence, separate from cumulative provider estimates.
use super::{observation::invalid_parts, Breakdown, Detail, Observation};
use serde_json::Value;

/// Handling of top-level prompt cache hit/miss counters in metered Chat.
/// Never substitutes for a missing canonical detail in a validator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Aliases {
    /// Merge compatible counters and reject conflicts.
    #[default]
    Recognize,
    /// Exclude both alternative counters from observation and validation.
    Ignore,
    /// Reject either key, even if null or equal to the canonical count.
    Reject,
}

/// Checked counters from one terminal usage event, not proof of clean EOF.
#[derive(Clone, Copy, Debug)]
pub struct UsageReport<'a> {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
    /// Normalized counters under the selected alias policy.
    pub breakdown: &'a Breakdown,
    cached_input: Detail<u64>,
    reasoning: Detail<u64>,
}

impl UsageReport<'_> {
    /// Canonical prompt_tokens_details.cached_tokens, before alias resolution.
    pub fn cached_input(&self) -> Detail<u64> {
        self.cached_input
    }

    /// Canonical completion_tokens_details.reasoning_tokens.
    pub fn reasoning(&self) -> Detail<u64> {
        self.reasoning
    }
}

// Borrow the original objects, never their contents across decoder calls.
pub(crate) struct OpenAiFrame<'a> {
    pub(super) usage: &'a Value,
    pub(super) prompt: Option<&'a Value>,
    pub(super) completion: Option<&'a Value>,
    pub(super) cached: Option<u64>,
}

fn detail(object: Option<&Value>, count: Option<u64>) -> Detail<u64> {
    match object {
        None => Detail::Absent,
        Some(Value::Null) => Detail::Null,
        Some(_) => count.map_or(Detail::Incomplete, Detail::Value),
    }
}

impl Observation {
    // A fresh observation and exactly one non-null report: no cumulative fallback.
    pub(crate) fn require_chat_usage(
        &mut self,
        frame: OpenAiFrame<'_>,
        validate: Option<fn(UsageReport<'_>) -> bool>,
    ) -> crate::Result<()> {
        let usage = frame.usage;
        let (Some(input), Some(output), Some(total)) = (
            self.usage.totals.input_tokens,
            self.usage.totals.output_tokens,
            self.reported_total(),
        ) else {
            return Err(crate::Error::Protocol("missing Chat token counts"));
        };
        self.invalid_usage |= input.checked_add(output) != Some(total)
            || !usage["input_tokens"].is_null()
            || !usage["output_tokens"].is_null()
            || !usage["input_tokens_details"].is_null()
            || !usage["output_tokens_details"].is_null();
        for (details, bound) in [(frame.prompt, input), (frame.completion, output)] {
            if let Some(fields) = details.and_then(Value::as_object) {
                self.invalid_usage |= fields.iter().any(|(key, value)| {
                    key.ends_with("_tokens") && value.as_u64().is_none_or(|n| n > bound)
                });
            }
        }
        let details = frame.completion.unwrap_or(&Value::Null);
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
        if let Some(accept) = validate {
            let report = UsageReport {
                input_tokens: input,
                output_tokens: output,
                total_tokens: total,
                breakdown: &self.usage,
                cached_input: detail(frame.prompt, frame.cached),
                reasoning: detail(frame.completion, self.usage.reasoning),
            };
            if !accept(report) {
                self.invalid_usage = true;
                return Err(crate::Error::Protocol("Chat usage rejected by validator"));
            }
        }
        Ok(())
    }
}
