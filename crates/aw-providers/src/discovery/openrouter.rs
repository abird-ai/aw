//! OpenRouter catalog dialect. Never inferred from model IDs or a Chat dialect.
use super::{discovery_endpoint, label};
use crate::{
    catalog::{ModelFacets, ModelInfo, RateUnit, ReasoningInfo, ReportedRate, ReportedTariff},
    config::{validate_model, CatalogRoute, Profile},
    Error, Result,
};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize)]
pub struct EndpointListing {
    pub model: String,
    pub source: String,
    pub fetched_at: u64,
    pub endpoints: Vec<EndpointInfo>,
}

/// One advertised variant, not a chosen route or a guaranteed price.
#[derive(Clone, Debug, Serialize)]
pub struct EndpointInfo {
    pub provider_name: String,
    pub name: String,
    pub tag: Option<String>,
    pub model_id: Option<String>,
    pub quantization: Option<String>,
    pub service_tier: Option<String>,
    pub status: Option<i64>,
    pub context_tokens: Option<u64>,
    pub max_prompt_tokens: Option<u64>,
    pub max_completion_tokens: Option<u64>,
    pub facets: ModelFacets,
}

pub(super) fn endpoint_url(profile: &Profile, model: &str) -> Result<Url> {
    if profile.adapter().endpoint.catalog != CatalogRoute::OpenRouter {
        return Err(Error::Unavailable(
            "endpoint discovery requires the OpenRouter catalog",
        ));
    }
    validate_model(model)?;
    let (author, slug) = model.split_once('/').ok_or(Error::Config(
        "endpoint discovery requires author/model".into(),
    ))?;
    for component in [author, slug] {
        if matches!(component, "" | "." | "..")
            || !component
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
        {
            return Err(Error::Config("invalid OpenRouter author/model".into()));
        }
    }
    let mut url = discovery_endpoint(profile)?;
    url.path_segments_mut()
        .map_err(|_| Error::Config("invalid catalog URL".into()))?
        .extend([author, slug, "endpoints"]);
    Ok(url)
}

pub(super) fn endpoints(model: &str, value: &Value) -> Result<Vec<EndpointInfo>> {
    let data = &value["data"];
    if data["id"].as_str() != Some(model) {
        return Err(Error::Protocol("endpoint catalog model mismatch"));
    }
    let entries = data["endpoints"]
        .as_array()
        .ok_or(Error::Protocol("missing endpoint array"))?;
    if entries.len() > 256 {
        return Err(Error::Limit("too many model endpoints"));
    }
    entries
        .iter()
        .map(|entry| {
            let required =
                |key| label(entry, key).ok_or(Error::Protocol("missing endpoint identity"));
            let limit = |key: &str| match &entry[key] {
                Value::Null => Ok(None),
                v => v
                    .as_u64()
                    .filter(|n| (1..=1_000_000_000).contains(n))
                    .map(Some)
                    .ok_or(Error::Protocol("invalid endpoint token limit")),
            };
            Ok(EndpointInfo {
                provider_name: required("provider_name")?,
                name: required("name")?,
                tag: label(entry, "tag"),
                model_id: label(entry, "model_id"),
                quantization: label(entry, "quantization"),
                service_tier: label(entry, "service_tier"),
                status: entry["status"].as_i64(),
                context_tokens: limit("context_length")?,
                max_prompt_tokens: limit("max_prompt_tokens")?,
                max_completion_tokens: limit("max_completion_tokens")?,
                facets: facets(entry)?,
            })
        })
        .collect()
}

pub(super) fn enrich(info: &mut ModelInfo, entry: &Value) -> Result<()> {
    info.facets = facets(entry)?;
    if info.facets.reasoning.is_some()
        || info
            .facets
            .supported_parameters
            .as_ref()
            .is_some_and(|list| {
                list.iter()
                    .any(|s| matches!(s.as_str(), "reasoning" | "reasoning_effort"))
            })
    {
        info.supports_thinking.get_or_insert(true);
    }
    Ok(())
}

fn facets(entry: &Value) -> Result<ModelFacets> {
    fn list(v: &Value) -> Result<Option<Vec<String>>> {
        Option::deserialize(v).map_err(|_| Error::Protocol("invalid model facet list"))
    }
    let reasoning = match &entry["reasoning"] {
        Value::Object(_) => Some(
            ReasoningInfo::deserialize(&entry["reasoning"])
                .map_err(|_| Error::Protocol("invalid model reasoning metadata"))?,
        ),
        Value::Bool(_) | Value::Null => None,
        _ => return Err(Error::Protocol("invalid model reasoning descriptor")),
    };
    let result = ModelFacets {
        input_modalities: list(&entry["architecture"]["input_modalities"])?,
        output_modalities: list(&entry["architecture"]["output_modalities"])?,
        supported_parameters: list(&entry["supported_parameters"])?,
        reasoning,
        tariff: tariff(&entry["pricing"])?,
    };
    result.validate()?;
    Ok(result)
}

fn tariff(pricing: &Value) -> Result<Option<ReportedTariff>> {
    if pricing.is_null() {
        return Ok(None);
    }
    let fields = pricing
        .as_object()
        .ok_or(Error::Protocol("invalid provider tariff"))?;
    let mut card = ReportedTariff {
        conditional: fields
            .get("overrides")
            .is_some_and(|v| !v.is_null() && !v.as_array().is_some_and(Vec::is_empty)),
        discounted: fields
            .get("discount")
            .is_some_and(|v| !v.is_null() && v.as_f64() != Some(0.0)),
        ..Default::default()
    };
    card.per_unit = unit_prices(pricing)?;
    if let Some(rules) = pricing["overrides"].as_array() {
        if rules.len() > 32 {
            return Err(Error::Limit("too many price overrides"));
        }
        for rule in rules {
            // Unknown conditions cannot be ignored: that would turn a
            // scoped price into an unconditional one.
            let Some(fields) = rule.as_object() else {
                break;
            };
            if fields.keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "min_prompt_tokens"
                        | "utc_start"
                        | "utc_end"
                        | "utc_days"
                        | "audio"
                        | "completion"
                        | "input_audio_cache"
                        | "input_cache_read"
                        | "input_cache_write"
                        | "input_cache_write_1h"
                        | "prompt"
                )
            }) {
                break;
            }
            let per_unit = unit_prices(rule)?;
            if per_unit.is_empty() {
                break;
            }
            card.rules.push(crate::catalog::RateRule {
                min_prompt_tokens: Option::deserialize(&rule["min_prompt_tokens"])
                    .map_err(|_| Error::Protocol("invalid token rate threshold"))?,
                utc_start: Option::deserialize(&rule["utc_start"])
                    .map_err(|_| Error::Protocol("invalid price window"))?,
                utc_end: Option::deserialize(&rule["utc_end"])
                    .map_err(|_| Error::Protocol("invalid price window"))?,
                utc_days: Option::deserialize(&rule["utc_days"])
                    .map_err(|_| Error::Protocol("invalid price weekdays"))?,
                per_unit,
            });
        }
        if card.rules.len() != rules.len() {
            card.rules.clear();
        }
    }
    Ok(Some(card))
}

fn unit_prices(pricing: &Value) -> Result<std::collections::BTreeMap<RateUnit, ReportedRate>> {
    use RateUnit::*;
    const FIELDS: &[(&str, RateUnit)] = &[
        ("prompt", InputToken),
        ("completion", OutputToken),
        ("input_cache_read", CacheReadToken),
        ("input_cache_write", CacheWriteToken),
        ("input_cache_write_1h", CacheWriteToken1h),
        ("internal_reasoning", ReasoningToken),
        ("audio", AudioInputToken),
        ("audio_output", AudioOutputToken),
        ("input_audio_cache", CachedAudioInputToken),
        ("image", ImageInput),
        ("image_output", ImageOutput),
        ("image_token", ImageToken),
        ("request", Request),
        ("web_search", WebSearch),
    ];
    let mut rates = std::collections::BTreeMap::new();
    for &(key, unit) in FIELDS {
        let rate = match &pricing[key] {
            Value::Null => continue,
            Value::String(s) if s == "-1" => ReportedRate::Dynamic,
            Value::String(s) => ReportedRate::Usd(s.clone()),
            _ => return Err(Error::Protocol("invalid provider unit price")),
        };
        rates.insert(unit, rate);
    }
    Ok(rates)
}
