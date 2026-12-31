//! Explicit bounded model discovery. This is descriptive catalog input, never
//! a grant to run a model, change account, or automatically select a new route.
mod openrouter;
use crate::{
    catalog::{ModelInfo, ModelOrigin},
    config::{valid_gemini_id, validate_model, CatalogRoute, DiscoveryMode, Profile, ProviderKind},
    transport, Error, Result,
};
use futures_util::StreamExt;
pub use openrouter::{EndpointInfo, EndpointListing};
use reqwest::Url;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    time::Duration,
};

const MAX_PAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 8 * 1024 * 1024;
const MAX_MODELS: usize = 2048;
const MAX_PAGES: usize = 16;

/// Both TUI onboarding and CLI use the same private cache and discovery source.
pub async fn discover_models(profile: &Profile) -> Result<Vec<String>> {
    if profile.discovery_mode() == DiscoveryMode::Manual {
        return crate::catalog::manual_models(profile);
    }
    crate::catalog::Cache::default_user()?
        .for_setup(profile)
        .await
}

pub(crate) fn require_online(profile: &Profile) -> Result<()> {
    if profile.discovery_mode() != DiscoveryMode::Online {
        return Err(Error::Denied(
            "online model discovery disabled by profile policy",
        ));
    }
    if profile.adapter().endpoint.catalog == CatalogRoute::Manual {
        return Err(Error::Unavailable("configure deployment names explicitly"));
    }
    profile.validate()
}

fn discovery_client(profile: &Profile) -> Result<reqwest::Client> {
    if profile.oauth_connector.is_some() {
        return Err(Error::Denied(
            "generic discovery cannot access OAuth/plan credentials",
        ));
    }
    let mut builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .no_proxy()
        .user_agent(concat!(
            "aw/",
            env!("CARGO_PKG_VERSION"),
            " model-discovery"
        ));
    if let Some(path) = &profile.ca_file {
        let file = std::fs::File::open(path)?;
        let mut bytes = Vec::new();
        file.take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > 1024 * 1024 {
            return Err(Error::Limit("CA file exceeds 1 MiB"));
        }
        let cert = reqwest::Certificate::from_pem(&bytes)
            .map_err(|_| Error::Config("invalid PEM certificate".into()))?;
        builder = builder.add_root_certificate(cert);
    }
    builder.build().map_err(transport)
}

async fn get_json(request: reqwest::RequestBuilder, bytes_total: &mut usize) -> Result<Value> {
    let response = request.send().await.map_err(transport)?;
    if !response.status().is_success() {
        return Err(Error::http(response.status().as_u16()));
    }
    if response
        .content_length()
        .is_some_and(|v| v > MAX_PAGE_BYTES as u64)
    {
        return Err(Error::Limit("model discovery page too large"));
    }
    let mut body = Vec::new();
    let mut chunks = response.bytes_stream();
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(transport)?;
        *bytes_total = bytes_total.saturating_add(chunk.len());
        if body.len().saturating_add(chunk.len()) > MAX_PAGE_BYTES || *bytes_total > MAX_TOTAL_BYTES
        {
            return Err(Error::Limit(
                "model discovery exceeds bounded response bytes",
            ));
        }
        body.extend_from_slice(&chunk);
    }
    aw_agent_core::json::object(&body, MAX_PAGE_BYTES, aw_agent_core::json::MAX_DEPTH)
        .map_err(|_| Error::Protocol("invalid model discovery JSON"))
}

/// One public, exact-model query. No inference credential, cache mutation,
/// routing, automatic follow-ups or alternate origins.
pub async fn fetch_endpoints(profile: &Profile, model: &str) -> Result<EndpointListing> {
    require_online(profile)?;
    if !profile.model_allowed(model) {
        return Err(Error::Denied("model excluded by profile policy"));
    }
    let url = openrouter::endpoint_url(profile, model)?;
    let client = discovery_client(profile)?;
    let value = get_json(client.get(url.clone()), &mut 0).await?;
    Ok(EndpointListing {
        model: model.into(),
        source: url.into(),
        fetched_at: crate::catalog::now()?,
        endpoints: openrouter::endpoints(model, &value)?,
    })
}

pub async fn fetch_catalog(profile: &Profile, secret: &[u8]) -> Result<Vec<ModelInfo>> {
    let mut models = fetch_catalog_raw(profile, secret).await?;
    models.retain(|info| profile.model_allowed(&info.id));
    Ok(models)
}

/// The shared cache needs the complete observation, not the caller's listing.
pub(crate) async fn fetch_catalog_raw(profile: &Profile, secret: &[u8]) -> Result<Vec<ModelInfo>> {
    require_online(profile)?;
    let client = discovery_client(profile)?;
    let base = discovery_endpoint(profile)?;
    let adapter = profile.adapter();
    let route = adapter.endpoint.catalog;
    let format = if matches!(route, CatalogRoute::Public(_)) {
        ProviderKind::Openai
    } else {
        profile.kind
    };
    if profile.kind == ProviderKind::Gemini && secret.is_empty() {
        return Err(Error::Config(
            "Gemini model discovery requires an API key".into(),
        ));
    }
    if profile.api_key_env.is_none() && profile.api_key_id.is_none() && !secret.is_empty() {
        return Err(Error::Denied(
            "discovery API key lacks an explicit credential reference",
        ));
    }
    let mut rows = CatalogRows::default();
    if profile.api_key_id.is_some() && !secret.is_empty() {
        rows.key = Some(std::str::from_utf8(secret).map_err(|_| Error::Denied("invalid API key"))?);
    }
    let mut cursors = BTreeSet::new();
    let mut cursor = None::<String>;
    let mut bytes_total = 0usize;
    for page in 0..MAX_PAGES {
        let mut endpoint = base.clone();
        if let Some(next) = cursor.as_deref() {
            match format {
                ProviderKind::Anthropic => {
                    endpoint.query_pairs_mut().append_pair("after_id", next);
                }
                ProviderKind::Gemini => {
                    endpoint.query_pairs_mut().append_pair("pageToken", next);
                }
                _ => return Err(Error::Protocol("provider returned unsupported pagination")),
            }
        }
        let request = adapter.catalog_request(client.get(endpoint), secret)?;
        let value = get_json(request, &mut bytes_total).await?;
        let next = collect_page(format, &value, route, &mut rows)?;
        let Some(next) = next else {
            let models = rows.into_models();
            if models.is_empty() {
                return Err(Error::Config(
                    "provider returned no usable models; enter a model ID manually".into(),
                ));
            }
            return Ok(models);
        };
        if next.trim().is_empty()
            || next.len() > 512
            || next.chars().any(char::is_control)
            || !cursors.insert(next.clone())
        {
            return Err(Error::Protocol("invalid/cyclic model pagination cursor"));
        }
        if page + 1 == MAX_PAGES {
            return Err(Error::Limit("model list requires more than 16 pages"));
        }
        cursor = Some(next);
    }
    Err(Error::Limit("model discovery was incomplete"))
}

pub(crate) fn discovery_endpoint(profile: &Profile) -> Result<Url> {
    let _ = profile.endpoint()?;
    let mut url = Url::parse(&profile.base_url)
        .map_err(|_| Error::Config("invalid provider base_url".into()))?;
    let prefix = url.path().trim_end_matches('/');
    match profile.adapter().endpoint.catalog {
        CatalogRoute::Manual => {
            return Err(Error::Unavailable("configure deployment names explicitly"))
        }
        CatalogRoute::Public(path) => url.set_path(path),
        CatalogRoute::Models | CatalogRoute::OpenRouter => {
            url.set_path(&format!("{prefix}/models"))
        }
        CatalogRoute::Tags => url.set_path(&format!("{prefix}/api/tags")),
    }
    Ok(url)
}

// A malformed ceiling cannot become an absent (unconstrained) observation.
fn token_limit(value: &Value) -> Result<Option<u64>> {
    match value {
        Value::Null => Ok(None),
        v => v
            .as_u64()
            .filter(|n| (1..=1_000_000_000).contains(n))
            .map(Some)
            .ok_or(Error::Protocol("invalid catalog token limit")),
    }
}

fn optional_object(value: &Value) -> Result<&Value> {
    match value {
        Value::Null | Value::Object(_) => Ok(value),
        _ => Err(Error::Protocol("invalid catalog object")),
    }
}

fn catalog_flag(value: &Value) -> Result<Option<bool>> {
    match value {
        Value::Null => Ok(None),
        Value::Bool(flag) => Ok(Some(*flag)),
        _ => Err(Error::Protocol("invalid catalog flag")),
    }
}

fn capability_flag(entry: &Value, group: &str, flag: &str) -> Result<Option<bool>> {
    let capabilities = optional_object(&entry["capabilities"])?;
    let details = optional_object(&capabilities[group])?;
    catalog_flag(&details[flag])
}

fn listed(value: &Value, name: &str) -> Result<Option<bool>> {
    match value {
        Value::Null => Ok(None),
        Value::Array(items) if items.iter().all(Value::is_string) => {
            Ok(Some(items.iter().any(|item| item == name)))
        }
        _ => Err(Error::Protocol("invalid catalog capability list")),
    }
}

// Keep explicit Gemini generation exclusions until every page agrees.
// Exclusions count toward the same bound but never enter the snapshot.
#[derive(Default)]
struct CatalogRows<'a> {
    models: BTreeMap<String, Option<ModelInfo>>,
    key: Option<&'a str>,
}

impl CatalogRows<'_> {
    fn record(&mut self, id: &str, info: Option<ModelInfo>) -> Result<()> {
        if self.key.is_some_and(|key| id.contains(key)) {
            return Err(Error::Protocol("invalid model catalog"));
        }
        if let Some(previous) = self.models.get(id) {
            if previous != &info {
                return Err(Error::Protocol("conflicting observations for one model ID"));
            }
            return Ok(());
        }
        if self.models.len() >= MAX_MODELS {
            return Err(Error::Limit("model list too large"));
        }
        self.models.insert(id.to_owned(), info);
        Ok(())
    }

    fn into_models(self) -> Vec<ModelInfo> {
        self.models.into_values().flatten().collect()
    }
}

fn collect_page(
    kind: ProviderKind,
    value: &Value,
    route: CatalogRoute,
    rows: &mut CatalogRows<'_>,
) -> Result<Option<String>> {
    let (field, primary) = match kind {
        ProviderKind::Openai
        | ProviderKind::OpenaiText
        | ProviderKind::Azure
        | ProviderKind::OpenaiResponses
        | ProviderKind::Anthropic => ("data", "id"),
        ProviderKind::Gemini | ProviderKind::Ollama => ("models", "name"),
    };
    let entries = value
        .get(field)
        .and_then(Value::as_array)
        .ok_or(Error::Protocol(
            "model discovery response missing model array",
        ))?;
    if entries.len() > MAX_MODELS {
        return Err(Error::Limit("model page too large"));
    }
    for entry in entries {
        let Some(raw) = entry.get(primary).and_then(Value::as_str).or_else(|| {
            if kind == ProviderKind::Ollama {
                entry.get("model").and_then(Value::as_str)
            } else {
                None
            }
        }) else {
            continue;
        };
        let id = if kind == ProviderKind::Gemini {
            let Some(id) = raw.strip_prefix("models/").filter(|id| valid_gemini_id(id)) else {
                continue;
            };
            if listed(&entry["supportedGenerationMethods"], "generateContent")? == Some(false) {
                rows.record(id, None)?;
                continue;
            }
            id
        } else {
            if validate_model(raw).is_err() {
                continue;
            }
            raw
        };
        let mut info = ModelInfo::configured(id.to_owned());
        info.origin = ModelOrigin::ProviderDiscovery;
        match kind {
            ProviderKind::Anthropic => {
                info.display_name = label(entry, "display_name");
                info.input_tokens = token_limit(&entry["max_input_tokens"])?;
                info.output_tokens = token_limit(&entry["max_tokens"])?;
                info.supports_thinking = capability_flag(entry, "thinking", "supported")?;
                // ModelInfo::validate checks the exact lifecycle vocabulary.
                info.lifecycle = match &entry["lifecycle"] {
                    Value::Null => None,
                    Value::String(status) => Some(status.clone()),
                    _ => return Err(Error::Protocol("invalid catalog lifecycle")),
                };
            }
            ProviderKind::Gemini => {
                info.display_name = label(entry, "displayName");
                info.input_tokens = token_limit(&entry["inputTokenLimit"])?;
                info.output_tokens = token_limit(&entry["outputTokenLimit"])?;
                info.supports_thinking = catalog_flag(&entry["thinking"])?;
            }
            ProviderKind::Openai
            | ProviderKind::OpenaiText
            | ProviderKind::Azure
            | ProviderKind::OpenaiResponses => {
                info.display_name = label(entry, "name");
                info.context_tokens = token_limit(&entry["context_length"])?;
                info.input_tokens = token_limit(&entry["max_input_tokens"])?;
                let top_provider = optional_object(&entry["top_provider"])?;
                info.output_tokens = token_limit(&entry["max_output_tokens"])?
                    .into_iter()
                    .chain(token_limit(&top_provider["max_completion_tokens"])?)
                    .min();
                // Compatible roots can expose opaque reasoning descriptors.
                // Only OpenRouter interprets those objects.
                let reasoning = &entry["reasoning"];
                info.supports_thinking = if route == CatalogRoute::Models && !reasoning.is_object()
                {
                    catalog_flag(reasoning)?
                } else {
                    reasoning.as_bool()
                };
                let parameters = &entry["supported_parameters"];
                let listed = listed(parameters, "tools")?;
                let calls = capability_flag(entry, "supports", "tool_calls")?;
                info.supports_tools = listed.into_iter().chain(calls).min();
                if route == CatalogRoute::OpenRouter {
                    openrouter::enrich(&mut info, entry)?;
                } else if route == CatalogRoute::Models
                    && parameters.as_array().is_some_and(Vec::is_empty)
                {
                    // Native names aren't normalized, but [] excludes every control.
                    info.facets.supported_parameters = Some(Vec::new());
                }
            }
            ProviderKind::Ollama => {
                // Ollama /api/tags contains storage metadata, not an input
                // token limit. No inference from model file sizes/names.
            }
        }
        info.validate()?;
        rows.record(id, Some(info))?;
    }
    let cursor = match kind {
        ProviderKind::Anthropic if catalog_flag(&value["has_more"])? == Some(true) => Some(
            value
                .get("last_id")
                .and_then(Value::as_str)
                .ok_or(Error::Protocol("Anthropic last_id missing"))?
                .to_owned(),
        ),
        ProviderKind::Gemini => match &value["nextPageToken"] {
            Value::Null => None,
            Value::String(token) => (!token.is_empty()).then(|| token.clone()),
            _ => return Err(Error::Protocol("invalid Gemini pagination token")),
        },
        _ => None,
    };
    Ok(cursor)
}
fn label(entry: &Value, key: &str) -> Option<String> {
    entry
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_page(
        kind: ProviderKind,
        value: &Value,
        openrouter: bool,
    ) -> Result<(Vec<ModelInfo>, Option<String>)> {
        let route = if openrouter {
            CatalogRoute::OpenRouter
        } else {
            CatalogRoute::Models
        };
        let mut rows = CatalogRows::default();
        let next = collect_page(kind, value, route, &mut rows)?;
        Ok((rows.into_models(), next))
    }

    fn profile(kind: ProviderKind, base_url: &str) -> Profile {
        Profile::for_endpoint(kind, base_url)
    }
    #[test]
    fn discovery_urls_follow_provider_wire_roots() {
        for (kind, url, expected) in [
            (
                ProviderKind::Openai,
                "https://example.test/v1",
                "https://example.test/v1/models",
            ),
            (
                ProviderKind::Anthropic,
                "https://api.anthropic.com/v1",
                "https://api.anthropic.com/v1/models",
            ),
            (
                ProviderKind::Gemini,
                "https://generativelanguage.googleapis.com/v1beta",
                "https://generativelanguage.googleapis.com/v1beta/models",
            ),
            (
                ProviderKind::Ollama,
                "http://127.0.0.1:11434",
                "http://127.0.0.1:11434/api/tags",
            ),
        ] {
            assert_eq!(
                discovery_endpoint(&profile(kind, url)).unwrap().as_str(),
                expected
            );
        }
    }
    #[tokio::test]
    async fn manual_candidates_must_fit_the_native_path_without_rewriting_ids() -> Result<()> {
        let bare = "gemini-test";
        let prefixed = "models/gemini-test";
        let nested = "models/models/gemini-test";
        let mut gemini = profile(ProviderKind::Gemini, "https://gemini.invalid/v1beta");
        gemini.policy.discovery = Some(DiscoveryMode::Manual);
        gemini.models = vec![bare.into(), prefixed.into(), nested.into()];
        assert_eq!(discover_models(&gemini).await?, [bare, prefixed]);
        gemini.policy.catalog = Some(vec![prefixed.into(), nested.into(), bare.into()]);
        assert_eq!(discover_models(&gemini).await?, [prefixed, bare]);

        let slash = "author/model";
        let mut azure = profile(ProviderKind::Azure, "https://azure.invalid");
        azure.policy.catalog = Some(vec!["deploy-1".into(), slash.into()]);
        assert_eq!(discover_models(&azure).await?, ["deploy-1"]);
        let mut chat = profile(ProviderKind::Openai, "https://chat.invalid/v1");
        chat.policy.catalog = Some(vec![slash.into()]);
        assert_eq!(discover_models(&chat).await?, [slash]);

        // A filtered-empty replacement does not restore configured IDs.
        gemini.policy.catalog = Some(vec![nested.into()]);
        assert!(discover_models(&gemini).await?.is_empty());
        assert!(gemini.effective_models().contains(nested));
        Ok(())
    }

    #[test]
    fn local_model_limits_are_not_inferred_from_the_display_name() {
        let data = serde_json::json!({"data":[{"id":"local","name":"Example/ArbitraryText","context_length":512,"max_output_tokens":128,"reasoning":false}]});
        let (models, _) = parse_page(ProviderKind::OpenaiText, &data, false).unwrap();
        assert_eq!(models[0].id, "local");
        assert_eq!(models[0].context_tokens, Some(512));
        assert_eq!(models[0].output_tokens, Some(128));
        assert_eq!(models[0].supports_thinking, Some(false));
    }

    #[test]
    fn simultaneous_catalog_limits_intersect_and_a_tool_denial_wins() {
        let data = serde_json::json!({"data":[
            {"id":"a", "max_output_tokens":512, "top_provider":{"max_completion_tokens":128},
             "supported_parameters":["tools"], "capabilities":{"supports":{"tool_calls":false}}},
            {"id":"b", "max_output_tokens":null, "top_provider":{"max_completion_tokens":64},
             "supported_parameters":[], "capabilities":{"supports":{"tool_calls":true}}}
        ]});
        let (models, _) = parse_page(ProviderKind::Openai, &data, true).unwrap();
        assert_eq!(models[0].output_tokens, Some(128));
        assert_eq!(models[1].output_tokens, Some(64));
        assert!(models.iter().all(|m| m.supports_tools == Some(false)));
    }

    #[test]
    fn native_empty_parameters_reject_deepseek_instant_but_not_omission() -> Result<()> {
        use crate::config::{Dialect, ReasoningEffort};
        use serde_json::json;

        let mut p = profile(ProviderKind::Openai, "https://deepseek.invalid");
        p.dialect = Some(Dialect::Deepseek);
        let omitted = p.resolve_model("writer")?;
        p.reasoning_effort = Some(ReasoningEffort::Instant);
        let instant = p.resolve_model("writer")?;

        let parse = |kind, route, entry: &Value| -> Result<ModelInfo> {
            let mut rows = CatalogRows::default();
            collect_page(kind, &json!({"data":[entry]}), route, &mut rows)?;
            Ok(rows.into_models().pop().unwrap())
        };
        for (entry, tools) in [
            (json!({"id":"writer"}), None),
            (json!({"id":"writer","supported_parameters":null}), None),
            (
                json!({"id":"writer","supported_parameters":["tools"]}),
                Some(true),
            ),
        ] {
            let model = parse(ProviderKind::Openai, CatalogRoute::Models, &entry)?;
            assert_eq!(model.supports_tools, tools);
            assert_eq!(model.facets.supported_parameters, None);
            model.admit(instant)?;
        }

        let empty = json!({"id":"writer","supported_parameters":[]});
        let model = parse(ProviderKind::Openai, CatalogRoute::Models, &empty)?;
        model.admit(omitted)?;
        assert!(matches!(
            model.admit(instant),
            Err(Error::Unavailable(
                "selected model rejects reasoning control"
            ))
        ));
        let responses = parse(ProviderKind::OpenaiResponses, CatalogRoute::Models, &empty)?;
        assert_eq!(responses.facets.supported_parameters, Some(vec![]));
        let public = CatalogRoute::Public("/inference/v1/models");
        let model = parse(ProviderKind::Openai, public, &empty)?;
        assert_eq!(model.facets.supported_parameters, None);
        assert_eq!(model.supports_tools, Some(false));
        Ok(())
    }

    #[test]
    fn router_prices_use_request_time_then_highest_exceeded_prompt_threshold() {
        use crate::{
            catalog::RateUnit::*,
            metering::{estimate, Breakdown, Gap, Quote},
        };
        use serde_json::json;
        let entry = json!({"data":[{"id":"demo/m","pricing":{
            "prompt":"1e-6","completion":"0.000004","internal_reasoning":"0.000005",
            "input_cache_read":"0","input_cache_write":"0.000002","input_cache_write_1h":"0.000008",
            "request":"0.25","web_search":"0.05",
            "overrides":[
                {"utc_days":["thursday"],"utc_start":2300,"utc_end":200,"prompt":"0.000002"},
                {"min_prompt_tokens":10,"prompt":"0.000003"},
                {"min_prompt_tokens":4,"completion":"0.000009"}]
        }}]});
        let (mut models, _) = parse_page(ProviderKind::Openai, &entry, true).unwrap();
        let tariff = models.pop().unwrap().facets.tariff.unwrap();
        let quote = Quote {
            model: "demo/m".into(),
            origin: crate::catalog::PriceOrigin::ProviderReported,
            observed_at: Some(0),
            tariff,
        };
        // Ten inclusive input tokens, three inclusive output tokens.
        let mut usage = Breakdown::from_disjoint_tokens(4, 2, 3, 2, 1, 1).unwrap();
        usage.web_searches = Some(1);
        let price = |u: &Breakdown, at| estimate(Some(&quote), u, Some(at));
        let result = price(&usage, 3600);
        assert_eq!(result.estimated_micro_usd(), Some(300043));
        assert_eq!(result.lines[&CacheReadToken].amount_pico_usd, Some(0));
        assert_eq!(result.lines[&CacheWriteToken].quantity, 2);
        assert_eq!(result.lines[&CacheWriteToken1h].quantity, 1);
        assert_eq!(result.lines[&OutputToken].quantity, 2);
        assert_eq!(price(&usage, 7200).estimated_micro_usd(), Some(300039));
        usage.totals.input_tokens = Some(11);
        // Higher band wins; the lower band's completion rate does not stack.
        assert_eq!(price(&usage, 3600).estimated_micro_usd(), Some(300040));
        let stale = price(&usage, 90000);
        assert!(stale.gaps.contains(&Gap::StaleQuote));
        assert!(stale.total_pico_usd().is_none());
        assert!(stale.subtotal_pico_usd.is_some());
        usage.write_1h = None;
        assert!(price(&usage, 3600)
            .gaps
            .contains(&Gap::UnknownWriteLifetime));
    }

    #[test]
    fn router_override_needs_a_price_not_just_a_condition() {
        use crate::metering::{Breakdown, Gap};
        use serde_json::json;

        let discover = |high: Value| {
            let page = json!({"data":[{"id":"demo/m","pricing":{
                "prompt":"1e-6","overrides":[{"min_prompt_tokens":4,"prompt":"3e-6"},high]
            }}]});
            let (mut models, _) = parse_page(ProviderKind::Openai, &page, true).unwrap();
            models.pop().unwrap().facets.tariff.unwrap()
        };
        let usage = |n| Breakdown::from_disjoint_tokens(n, 0, 0, 0, 0, 0).unwrap();
        let unknown = discover(json!({"min_prompt_tokens":10}));
        // Do not treat a partially understood rule list as a usable tariff.
        for n in [4, 10, 11] {
            let estimate = unknown.estimate(&usage(n), None);
            assert_eq!(estimate.gaps, [Gap::UnresolvedRule].into());
            assert_eq!(estimate.subtotal_pico_usd, None);
        }
        for (rate, expected) in [("0", 0), ("1e-6", 11)] {
            let card = discover(json!({"min_prompt_tokens":10, "prompt":rate}));
            assert_eq!(
                card.estimate(&usage(10), None).estimated_micro_usd(),
                Some(30)
            );
            assert_eq!(
                card.estimate(&usage(11), None).estimated_micro_usd(),
                Some(expected)
            );
        }
    }

    #[test]
    fn router_only_needs_time_for_a_band_that_can_win() {
        use crate::metering::{Breakdown, Gap};
        let entry = serde_json::json!({"data":[{"id":"demo/m","pricing":{
            "prompt":"1e-6","completion":"1e-6",
            "overrides":[
                {"min_prompt_tokens":4,"utc_days":["thursday"],"completion":"9e-6"},
                {"min_prompt_tokens":10,"prompt":"3e-6"}]
        }}]});
        let (mut models, _) = parse_page(ProviderKind::Openai, &entry, true).unwrap();
        let mut tariff = models.pop().unwrap().facets.tariff.unwrap();
        let usage = |n| Breakdown::from_disjoint_tokens(n, 1, 0, 0, 0, 0).unwrap();
        assert!(tariff
            .estimate(&usage(10), None)
            .gaps
            .contains(&Gap::UnresolvedRule));
        for _ in 0..2 {
            // The smaller band's output rate never stacks on the higher one.
            let result = tariff.estimate(&usage(11), None);
            assert_eq!(result.estimated_micro_usd(), Some(34), "{:?}", result.gaps);
            tariff.rules.reverse();
        }
        // A possible tie or an independent time override still needs UTC.
        for threshold in [Some(10), None] {
            tariff.rules[0].min_prompt_tokens = threshold;
            assert!(tariff
                .estimate(&usage(11), None)
                .gaps
                .contains(&Gap::UnresolvedRule));
        }
    }

    #[test]
    fn router_cached_audio_needs_an_observed_split() {
        use crate::{
            catalog::RateUnit::*,
            metering::{Gap, Observation},
        };
        use serde_json::json;
        let entry = json!({"data":[{"id":"demo/m","pricing":{
            "prompt":"1e-6","completion":"1e-6","audio":"2e-6","request":"4e-6",
            "overrides":[{"min_prompt_tokens":6,"input_audio_cache":"3e-6"}]
        }}]});
        let (mut models, _) = parse_page(ProviderKind::Openai, &entry, true).unwrap();
        let tariff = models.pop().unwrap().facets.tariff.unwrap();
        let mut obs = Observation::default();
        obs.openai(
            &json!({"usage":{"prompt_tokens":6,"completion_tokens":2,
            "prompt_tokens_details":{"audio_tokens":5}}}),
            "",
            false,
        );
        let price = |obs: &Observation| tariff.estimate(&obs.usage, None);
        assert_eq!(price(&obs).estimated_micro_usd(), Some(17));

        // Only the higher band prices cached audio. No generic read rate.
        obs.openai(&json!({"usage":{"prompt_tokens":7}}), "", false);
        let partial = price(&obs);
        assert_eq!(partial.estimated_micro_usd(), None);
        assert!(partial
            .gaps
            .contains(&Gap::MissingDetail(CachedAudioInputToken)));
        assert!(!partial.lines.contains_key(&AudioInputToken));
        assert_eq!(partial.subtotal_pico_usd, Some(6_000_000)); // request and output
        let mut all_misses = obs.clone();
        all_misses.openai(&json!({"usage":{"prompt_cache_miss_tokens":7}}), "", false);
        assert_eq!(price(&all_misses).estimated_micro_usd(), Some(18));
        obs.openai(
            &json!({"usage":{"prompt_tokens_details":{"cached_tokens":0}}}),
            "",
            false,
        );
        assert_eq!(price(&obs).estimated_micro_usd(), Some(18));
    }

    #[test]
    fn router_variants_are_bounded_exact_and_not_inference_routes() {
        use crate::catalog::{RateUnit, ReportedRate};
        use serde_json::json;
        let mut p = crate::config::Preset::named("openrouter")
            .unwrap()
            .profile();
        let id = "author/name:free";
        assert_eq!(
            openrouter::endpoint_url(&p, id).unwrap().as_str(),
            "https://openrouter.ai/api/v1/models/author/name:free/endpoints"
        );
        for invalid in [
            "author",
            "../name",
            "author/..",
            "a/b/c",
            "a/%2F",
            "a/b?query",
            "a/",
        ] {
            assert!(openrouter::endpoint_url(&p, invalid).is_err());
        }
        p.apply_api_overrides(None, Some("https://proxy.example/v1"), None)
            .unwrap();
        assert!(openrouter::endpoint_url(&p, id).is_err());
        let data = json!({"data":{"id":id,"endpoints":[
            {"provider_name":"P","name":"Variant","tag":"p/base","context_length":1024,
                "supported_parameters":["tools"],"pricing":{"prompt":"-1","completion":"0","image":"1.50"}},
            {"provider_name":"P","name":"Variant","tag":"p/high","context_length":2048,
                "max_prompt_tokens":1800,"max_completion_tokens":256,"status":0,
                "pricing":{"prompt":"0","completion":"0","overrides":[{"condition":{}}]}}
        ]}});
        let variants = openrouter::endpoints(id, &data).unwrap();
        assert_eq!(variants.len(), 2);
        assert_eq!(variants[1].max_prompt_tokens, Some(1800));
        assert_ne!(variants[0].tag, variants[1].tag);
        let card = variants[0].facets.tariff.as_ref().unwrap();
        assert_eq!(card.per_unit[&RateUnit::InputToken], ReportedRate::Dynamic);
        assert_eq!(
            card.per_unit[&RateUnit::ImageInput],
            ReportedRate::Usd("1.50".into())
        );
        assert_eq!(card.token_pricing(), None);
        let conditional = variants[1].facets.tariff.as_ref().unwrap();
        assert!(conditional.conditional && conditional.token_pricing().is_none());
        assert!(openrouter::endpoints("other/id", &data).is_err());
        let mut bad = data;
        bad["data"]["endpoints"][1]["pricing"]["prompt"] = json!("-2");
        assert!(openrouter::endpoints(id, &bad).is_err());
    }

    #[test]
    fn explicit_off_must_match_the_advertised_wire_effort() -> Result<()> {
        use crate::config::{Dialect, ReasoningEffort, RequestOptions};
        use serde_json::json;

        let mut profile = Profile::for_endpoint(ProviderKind::Openai, "https://router.invalid");
        profile.dialect = Some(Dialect::Openrouter);
        profile.temperature = Some(0.2);
        let (entries, _) = parse_page(
            ProviderKind::Openai,
            &json!({"data":[{
                "id":"writer", "supported_parameters":["temperature","reasoning"],
                "reasoning":{"default_enabled":true,"supported_efforts":[null,"high"]}
            }]}),
            true,
        )?;
        let mut model = entries.into_iter().next().unwrap();
        let off = profile.resolve_request(
            "writer",
            &RequestOptions {
                reasoning_effort: Some(ReasoningEffort::Instant),
                ..Default::default()
            },
        )?;
        // Omission conflicts with inherited sampling. JSON null is not the string "none".
        assert!(model.admit(profile.resolve_model("writer")?).is_err());
        assert!(model.admit(off).is_err());
        let details = model.facets.reasoning.as_mut().unwrap();
        details.supported_efforts = Some(vec![Some("none".into())]);
        model.admit(off)?;
        // Deterministic text never sends an off switch, even for explicit instant.
        profile.dialect = Some(Dialect::DeterministicText);
        profile.temperature = None;
        let omitted = profile.resolve_model("writer")?;
        profile.reasoning_effort = Some(ReasoningEffort::Instant);
        let instant = profile.resolve_model("writer")?;
        let checks = [model.admit(omitted), model.admit(instant)];
        assert!(checks.iter().all(Result::is_err), "{checks:?}");
        model.facets.reasoning.as_mut().unwrap().default_enabled = Some(false);
        model.admit(instant)?;
        model.facets.reasoning.as_mut().unwrap().mandatory = Some(true);
        assert!(model.admit(off).is_err());
        Ok(())
    }

    #[test]
    fn messages_disabled_is_not_a_wire_effort() -> Result<()> {
        use crate::config::ReasoningEffort;

        let mut profile =
            Profile::for_endpoint(ProviderKind::Anthropic, "https://messages.invalid");
        let mut model = ModelInfo::configured("writer".into());
        let details = model.facets.reasoning.get_or_insert_default();
        details.supported_efforts = Some(vec![Some("low".into())]);

        profile.reasoning_effort = Some(ReasoningEffort::High);
        assert!(model.admit(profile.resolve_model("writer")?).is_err());
        profile.reasoning_effort = Some(ReasoningEffort::Instant);
        let off = profile.resolve_model("writer")?;
        model.admit(off)?;
        model.facets.reasoning.as_mut().unwrap().mandatory = Some(true);
        assert!(model.admit(off).is_err());
        Ok(())
    }

    #[test]
    fn native_ollama_high_is_a_thinking_switch_not_a_wire_effort() -> Result<()> {
        use crate::config::ReasoningEffort;

        let mut profile = Profile::for_endpoint(ProviderKind::Ollama, "http://localhost:11434");
        profile.reasoning_effort = Some(ReasoningEffort::High);
        let high = profile.resolve_model("writer")?;
        let mut model = ModelInfo::configured("writer".into());
        let details = model.facets.reasoning.get_or_insert_default();
        details.supported_efforts = Some(vec![Some("low".into())]);
        model.admit(high)?;
        model.supports_thinking = Some(false);
        assert!(model.admit(high).is_err());
        Ok(())
    }

    #[test]
    fn empty_parameters_exclude_native_switches_but_not_inferred_defaults() -> Result<()> {
        use crate::config::{GenerationOptions, ReasoningEffort};

        let mut ollama = profile(ProviderKind::Ollama, "http://localhost:11434");
        let off = ollama.resolve_model("writer")?; // Always sends a boolean.
        ollama.reasoning_effort = Some(ReasoningEffort::High);

        let mut gemini = profile(ProviderKind::Gemini, "https://gemini.invalid");
        let flash = "gemini-2.5-flash-lite";
        let inferred = gemini.resolve_model(flash)?;
        gemini.reasoning_effort = Some(ReasoningEffort::Instant);
        let disabled = gemini.resolve_model(flash)?;
        gemini.reasoning_effort = None;
        gemini.options = Some(GenerationOptions::Gemini {
            thinking_budget: -1,
        });

        for (id, contract) in [
            ("writer", off),
            ("writer", ollama.resolve_model("writer")?),
            (flash, disabled),
            (flash, gemini.resolve_model(flash)?),
        ] {
            let mut model = ModelInfo::configured(id.into());
            model.admit(contract)?;
            model.facets.supported_parameters = Some(vec![]);
            if id == flash {
                model.admit(inferred)?;
            }
            assert!(matches!(
                model.admit(contract),
                Err(Error::Unavailable(
                    "selected model rejects reasoning control"
                ))
            ));
        }
        Ok(())
    }

    #[test]
    fn native_reasoning_and_lifecycle_reject_malformed_observations() -> Result<()> {
        use crate::config::ReasoningEffort;
        use serde_json::json;

        for (kind, field, denial, invalid) in [
            (
                ProviderKind::Openai,
                "reasoning",
                json!(false),
                [json!("false"), json!([])],
            ),
            (
                ProviderKind::Anthropic,
                "lifecycle",
                json!("retired"),
                [json!(false), json!("retired ")],
            ),
        ] {
            let mut p = profile(kind, "https://models.invalid/v1");
            if kind == ProviderKind::Openai {
                p.reasoning_effort = Some(ReasoningEffort::High);
            }
            let contract = p.resolve_model("writer")?;
            let parse = |value| {
                parse_page(
                    kind,
                    &json!({"data":[{"id":"writer",(field):value}]}),
                    false,
                )
            };
            let (models, _) = parse(denial)?;
            assert!(matches!(
                models[0].admit(contract),
                Err(Error::Unavailable(_))
            ));
            let (unknown, _) = parse(Value::Null)?;
            unknown[0].admit(contract)?;
            for bad in invalid {
                assert!(parse(bad.clone()).is_err(), "{field}: {bad}");
            }
        }
        Ok(())
    }

    #[test]
    fn malformed_catalog_fields_are_not_absent_observations() {
        use serde_json::json;
        let anthropic = json!({"data":[{"id":"writer"}],"has_more":"true","last_id":"writer"});
        assert!(parse_page(ProviderKind::Anthropic, &anthropic, false).is_err());
        let gemini = |entry| parse_page(ProviderKind::Gemini, &json!({"models":[entry]}), false);
        assert!(gemini(json!({"name":"models/writer","thinking":"false"})).is_err());
        assert!(gemini(json!({"name":"models/writer",
            "supportedGenerationMethods":["generateContent", false]}))
        .is_err());
        let capabilities = |kind, value| {
            parse_page(
                kind,
                &json!({"data":[{"id":"writer","capabilities":value}]}),
                false,
            )
        };
        for (kind, field) in [
            (ProviderKind::Openai, "supports"),
            (ProviderKind::Anthropic, "thinking"),
        ] {
            assert!(capabilities(kind, json!([])).is_err());
            assert!(capabilities(kind, json!({(field):false})).is_err());
            let (models, _) = capabilities(kind, json!({(field):null})).unwrap();
            assert_eq!(models[0].supports_tools, None);
            assert_eq!(models[0].supports_thinking, None);
        }
        let tools = json!({"data":[{"id":"writer","capabilities":{"supports":{"tool_calls":0}}}]});
        assert!(parse_page(ProviderKind::Openai, &tools, false).is_err());
        let router = |architecture| {
            parse_page(
                ProviderKind::Openai,
                &json!({"data":[
                    {"id":"writer","architecture":architecture,"top_provider":null}
                ]}),
                true,
            )
        };
        assert!(router(json!([{"input_modalities":["image"]}])).is_err());
        let (models, _) = router(Value::Null).unwrap();
        assert!(models[0].facets.input_modalities.is_none());
        assert!(models[0].output_tokens.is_none());
        let (entries, cursor) = gemini(json!({"name":"models/writer"})).unwrap();
        assert_eq!(entries[0].supports_thinking, None);
        assert_eq!(cursor, None);
    }

    #[test]
    fn parses_provider_metadata_and_self_reported_rates_without_inventing_unknowns() {
        let (openai, _) = parse_page(
            ProviderKind::Openai,
            &serde_json::json!({"data":[{"id":"gpt-a"},{"id":"gpt-b"}]}),
            false,
        )
        .unwrap();
        assert_eq!(openai.len(), 2);
        assert_eq!(openai[0].token_pricing(), None);
        assert_eq!(openai[0].context_tokens, None);
        let (anthropic, next) = parse_page(ProviderKind::Anthropic,
            &serde_json::json!({"data":[{"id":"claude-test","max_input_tokens":200000,
              "max_tokens":64000,"capabilities":{"thinking":{"supported":true}},"lifecycle":"active"}],
              "has_more":true,"last_id":"claude-test"}),false).unwrap();
        assert_eq!(next.as_deref(), Some("claude-test"));
        assert_eq!(anthropic[0].input_tokens, Some(200000));
        assert_eq!(anthropic[0].context_tokens, None);
        assert_eq!(anthropic[0].supports_thinking, Some(true));
        let (gemini,_) = parse_page(ProviderKind::Gemini,
            &serde_json::json!({"models":[
              {"name":"models/gemini-test","inputTokenLimit":1048576,
               "outputTokenLimit":64000,"supportedGenerationMethods":["generateContent"],"thinking":true},
              {"name":"models/embed","supportedGenerationMethods":["embedContent"]},
              {"name":"models/models/gemini-test"},
              {"name":"models/.."},
              {"name":"models/bad?id"}]}),false).unwrap();
        assert_eq!(gemini.len(), 1);
        assert_eq!(gemini[0].output_tokens, Some(64000));
        let (ollama, _) = parse_page(
            ProviderKind::Ollama,
            &serde_json::json!({"models":[{"name":"qwen:cloud"},{"model":"glm:latest"}]}),
            false,
        )
        .unwrap();
        assert_eq!(ollama.len(), 2);
        assert!(ollama.iter().all(|m| m.context_tokens.is_none()));
        let entry = serde_json::json!({"data":[{"id":"openai/example",
          "context_length":123456,"top_provider":{"max_completion_tokens":5120},
          "architecture":{"input_modalities":["text","image"],"output_modalities":["text","audio"]},
          "supported_parameters":["tools"],"reasoning":{"mandatory":true,"supported_efforts":[null,"high"],"supports_max_tokens":false},
          "pricing":{"prompt":"0.000003","completion":"0.000015","input_cache_write_1h":"0.000007","internal_reasoning":"0"}}]});
        let (third_party, _) = parse_page(ProviderKind::Openai, &entry, false).unwrap();
        assert_eq!(third_party[0].token_pricing(), None);
        let (rated, _) = parse_page(ProviderKind::Openai, &entry, true).unwrap();
        assert_eq!(rated[0].supports_thinking, Some(true));
        let info = &rated[0];
        let reasoning = info.facets.reasoning.as_ref().unwrap();
        assert_eq!(
            reasoning.supported_efforts,
            Some(vec![None, Some("high".into())])
        );
        assert_eq!(reasoning.mandatory, Some(true));
        assert_eq!(info.observed_capabilities().image_input, Some(true));
        assert_eq!(info.observed_capabilities().audio_input, Some(false));
        assert_eq!(
            info.token_pricing().unwrap().cache_write_micro_usd_per_mtok,
            None
        );
        let mut p = crate::config::Preset::named("openrouter")
            .unwrap()
            .profile();
        p.capabilities.context_tokens = Some(4096);
        p.capabilities.tools = Some(false);
        let view = crate::catalog::ModelView::new(&p, info.clone(), None).unwrap();
        assert_eq!(view.projected.context_tokens, Some(4096));
        assert_eq!(view.info.context_tokens, Some(123456));
        assert_eq!(view.projected.tools, Some(false));
        assert_eq!(view.info.supports_tools, Some(true));
        assert_eq!(view.local.capabilities.thinking, None);
        assert!(p.effective_models().is_empty());

        use crate::config::{GenerationOptions, RouterReasoning};
        let resolve = |reasoning| {
            let request = crate::config::RequestOptions {
                options: Some(GenerationOptions::Openrouter { reasoning }),
                ..Default::default()
            };
            p.resolve_request(&info.id, &request)
        };
        let contract = |reasoning| resolve(reasoning).unwrap();
        let admit = |reasoning| info.admit(contract(reasoning));
        use crate::config::ReasoningEffort::{High, Low};
        assert!(admit(RouterReasoning::Disabled).is_err());
        assert!(admit(RouterReasoning::MaxTokens(64)).is_err());
        assert!(admit(RouterReasoning::Effort(Low)).is_err());
        assert_eq!(
            admit(RouterReasoning::Effort(High)).unwrap().tools,
            Some(false)
        );
        // Neither a caller max_tokens nor a reasoning descriptor is required
        // to enforce known output and context ceilings.
        let mut budgeted = info.clone();
        budgeted.facets.reasoning = None;
        let budget = |n| contract(RouterReasoning::MaxTokens(n));
        assert!(budgeted.admit(budget(64)).is_err());
        budgeted.facets.supported_parameters = Some(vec!["reasoning_effort".into()]);
        assert!(budgeted
            .admit(contract(RouterReasoning::Effort(High)))
            .is_ok());
        assert!(budgeted.admit(budget(64)).is_err());
        budgeted.facets.supported_parameters = Some(vec!["reasoning".into()]);
        assert_eq!(budget(4095).max_tokens, None);
        assert!(resolve(RouterReasoning::MaxTokens(4096)).is_err());
        budgeted.context_tokens = Some(1024);
        assert!(budgeted.admit(budget(1023)).is_ok());
        assert!(budgeted.admit(budget(1024)).is_err());
        budgeted.output_tokens = Some(512);
        assert!(budgeted.admit(budget(511)).is_ok());
        assert!(budgeted.admit(budget(512)).is_err());
        assert_eq!(third_party[0].supports_thinking, None);
        assert_eq!(
            rated[0]
                .token_pricing()
                .as_ref()
                .unwrap()
                .input_micro_usd_per_mtok,
            3_000_000
        );
        assert_eq!(
            rated[0]
                .token_pricing()
                .as_ref()
                .unwrap()
                .output_micro_usd_per_mtok,
            15_000_000
        );
        assert_eq!(
            rated[0].token_pricing().as_ref().unwrap().origin,
            crate::catalog::PriceOrigin::ProviderReported
        );
    }
}
