//! Shared typed CLI model/catalog verbs for both std minimal and full builds.
//! Query/list are offline by default; refresh and endpoints are explicit network operations.
use aw::{
    catalog::{
        parse_usd_per_mtok, Cache, ModelDetail, ModelInfo, ModelView, PriceOrigin, Pricing, View,
    },
    config::{self, Profile},
    metering::{self, Breakdown, Charge, CreditPolicy, Currency},
    terminal, Error, Result,
};
use clap::{Args, Subcommand};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, clap::ValueEnum)]
enum PriceScope {
    /// Per named connection, with shared endpoint rates as defaults.
    Connection,
    /// Shared by connections selecting the same endpoint and credential reference.
    Endpoint,
}

#[derive(Args, Debug)]
pub(crate) struct Scope {
    /// Explicit saved provider profile; defaults to current configured profile.
    #[arg(short = 'p', long, env = "AW_PROFILE")]
    profile: Option<String>,
    /// Explicit aw config file; never search a project config implicitly.
    #[arg(long)]
    config: Option<PathBuf>,
    /// Organization policy ID to inspect; not an authorization or store lookup.
    #[arg(long = "model-organization")]
    organization: Option<String>,
    /// Inspect policy for this exact workspace ID (no store lookup or access grant).
    #[arg(long = "model-workspace")]
    workspace: Option<String>,
    /// Evaluate the exact project root instead of the current directory.
    #[arg(long = "model-project")]
    project: Option<PathBuf>,
    /// Apply a temporary, typed model policy (JSON); never saved.
    #[arg(long = "model-policy", value_name = "JSON")]
    model_policy: Option<String>,
    /// Select the user rate layer to inspect or edit.
    #[arg(long = "model-price-scope", value_enum, default_value = "connection")]
    price_scope: PriceScope,
    /// Write structured JSON instead of concise table output.
    #[arg(long)]
    json: bool,
}

#[derive(Subcommand, Debug)]
pub(crate) enum Action {
    /// List configured and cached models; strictly offline unless --refresh.
    List {
        #[command(flatten)]
        scope: Scope,
        /// Explicitly contact the selected provider and refresh local metadata.
        #[arg(long)]
        refresh: bool,
    },
    /// Show metadata for a single model, including unknown fields.
    Show {
        model: String,
        #[command(flatten)]
        scope: Scope,
    },
    /// Query public OpenRouter serving variants for exactly one author/model.
    Endpoints {
        model: String,
        #[command(flatten)]
        scope: Scope,
    },
    /// Explicitly refresh this provider's discovery cache over the network.
    Refresh {
        #[command(flatten)]
        scope: Scope,
    },
    /// Set, inspect, remove or estimate user-supplied API rates (USD/MTok).
    Price {
        #[command(subcommand)]
        action: PriceAction,
    },
}

#[derive(Subcommand, Debug)]
pub(crate) enum PriceAction {
    /// Inspect known provider rates or user overrides; unknown isn't zero.
    Show {
        model: String,
        #[command(flatten)]
        scope: Scope,
    },
    /// Explicit model rate override for the selected scope; no billed-cost claims.
    Set {
        model: String,
        /// USD per one million ordinary input tokens, as a plain decimal.
        #[arg(long = "input-usd-per-mtok")]
        input: String,
        /// USD per one million output tokens, as a plain decimal.
        #[arg(long = "output-usd-per-mtok")]
        output: String,
        /// Optional USD per million cache-read input tokens.
        #[arg(long = "cache-read-usd-per-mtok")]
        cache_read: Option<String>,
        /// Optional USD per million cache-write input tokens.
        #[arg(long = "cache-write-usd-per-mtok")]
        cache_write: Option<String>,
        #[command(flatten)]
        scope: Scope,
    },
    /// Remove a user override from this layer only; reveal any underlying rate.
    Remove {
        model: String,
        #[command(flatten)]
        scope: Scope,
    },
    /// Estimate one request from disjoint quantities, never an invoice.
    Estimate {
        model: String,
        /// Ordinary input only, excluding all cache counters.
        #[arg(long = "input-tokens")]
        input: u64,
        /// Ordinary output only, excluding separate reasoning tokens.
        #[arg(long = "output-tokens")]
        output: u64,
        #[arg(long = "cache-read-tokens", default_value_t = 0)]
        cache_read: u64,
        #[arg(long = "cache-write-tokens", default_value_t = 0)]
        cache_write: u64,
        /// Additional one-hour cache writes, not included in ordinary writes.
        #[arg(long = "model-cache-write-1h-tokens", default_value_t = 0)]
        write_1h: u64,
        #[arg(long = "model-reasoning-tokens", default_value_t = 0)]
        reasoning: u64,
        /// Number of input images for cards with a separate per-image fee.
        #[arg(long = "model-input-images", default_value_t = 0)]
        input_images: u64,
        #[arg(long = "model-web-searches", default_value_t = 0)]
        web_searches: u64,
        /// Optional user-supplied USD charge to compare (not a billing lookup).
        #[arg(long = "model-reported-usd")]
        reported_usd: Option<String>,
        #[command(flatten)]
        scope: Scope,
    },
}
#[derive(Subcommand, Debug)]
pub(crate) enum TopCommand {
    /// Inspect the exact compiled flag names and categories.
    Cli {
        #[command(subcommand)]
        action: crate::cli_taxonomy::Action,
    },
    /// Versioned local headless Agent RPC over stdio. Other Agent flags precede rpc.
    Rpc {
        /// Use strict JSONL-only stdin/stdout. This is not a TCP server.
        #[arg(long, required = true)]
        stdio: bool,
    },
    /// Inspect explicitly selected MCP servers; never grant tools or call a model.
    Mcp {
        #[command(flatten)]
        options: aw_mcp::Options,
        #[command(subcommand)]
        action: Option<aw_mcp::DataAction>,
        #[arg(long)]
        json: bool,
    },
    /// Explicitly inspect process extensions; registration never grants execution.
    Extension {
        #[command(flatten)]
        options: aw_extensions::Options,
        #[command(subcommand)]
        action: Option<aw_extensions::Action>,
        #[arg(long)]
        json: bool,
    },
    /// Inspect/discover models, capabilities and user-priced estimates.
    Model {
        #[command(subcommand)]
        command: Action,
    },
}
pub(crate) fn parse_policy(input: &str) -> Result<config::ModelPolicy> {
    if input.len() > 64 * 1024 {
        return Err(Error::Limit("model policy exceeds 64 KiB"));
    }
    // One setting should not require the full selector tree. Reject mixed shapes.
    serde_json::from_str(input)
        .or_else(|_| {
            serde_json::from_str(input).map(|defaults| config::ModelPolicy {
                defaults,
                ..Default::default()
            })
        })
        .map_err(|_| {
            Error::Config(
                "expected model settings or a model policy JSON object; see examples/config.toml"
                    .into(),
            )
        })
}

pub(crate) fn apply_startup(
    profile: &mut Profile,
    json: Option<&str>,
    max_tokens: Option<u32>,
    fresh: bool,
) -> Result<()> {
    if json.is_some() || max_tokens.is_some() {
        let mut policy = json.map(parse_policy).transpose()?.unwrap_or_default();
        if let Some(n) = max_tokens {
            policy.defaults.max_tokens = Some(n);
            for settings in policy.models.values_mut() {
                settings.max_tokens = Some(n);
            }
        }
        *profile = profile.with_session_policy(Some(policy))?;
    }
    if fresh {
        profile.select_policy_default()?;
    }
    if let Some(id) = &profile.model {
        profile.resolve_model(id)?;
    }
    Ok(())
}

fn profile(scope: &Scope) -> Result<(String, Profile, Cache)> {
    let mut file = aw::connection_keys::load(scope.config.as_deref())?;
    file.model_scope = config::ModelScope {
        organization: scope.organization.clone(),
        user: Some(aw::PrincipalId::new(aw_platform::local_principal()?)?),
        workspace: scope.workspace.clone(),
        project: Some(
            scope
                .project
                .as_deref()
                .unwrap_or(std::path::Path::new("."))
                .canonicalize()?,
        ),
    };
    let id = scope
        .profile
        .as_deref()
        .or(file.default_profile.as_deref())
        .unwrap_or("ollama");
    let selected = file
        .connection(id)
        .ok_or_else(|| Error::Config(format!("unknown provider profile '{id}'")))?;
    let selected = match scope.model_policy.as_deref() {
        Some(input) => selected.with_session_policy(Some(parse_policy(input)?))?,
        None => selected,
    };
    selected.validate()?;
    let cache = Cache::default_user()?;
    let cache = match scope.price_scope {
        PriceScope::Connection => cache.for_connection(id)?,
        PriceScope::Endpoint => cache,
    };
    Ok((id.to_owned(), selected, cache))
}
pub(crate) fn session_models(
    settings: &config::Settings,
    input: Option<&str>,
    feedback: &mut crate::tui::feedback::Feedback,
) -> Result<()> {
    let cache = Cache::default_user()?.for_connection(&settings.profile_name)?;
    let view = match input {
        None => cache.view(&settings.profile)?,
        Some("refresh") => runtime()?.block_on(cache.refresh(&settings.profile))?,
        _ => return Err(Error::Config("use /models or /models refresh".into())),
    };
    fmt_model_lines(&settings.profile_name, &view, |args| feedback.line(args));
    Ok(())
}

fn fmt_models(name: &str, view: &View, json: bool) -> Result<()> {
    if json {
        let result = serde_json::json!({
            "profile":name, "provider":view.provider, "endpoint":view.endpoint,
            "fetched_at":view.fetched_at, "fresh":view.fresh, "models":view.models
        });
        println!("{}", result);
    } else {
        fmt_model_lines(name, view, |args| println!("{args}"));
    }
    Ok(())
}

fn fmt_model_lines(name: &str, view: &View, mut line: impl FnMut(std::fmt::Arguments<'_>)) {
    line(format_args!(
        "{} · {} · {}",
        terminal::safe_text(name),
        terminal::safe_text(&view.provider),
        if view.fetched_at.is_none() {
            "offline · no discovery snapshot"
        } else if view.fresh {
            "fresh cache"
        } else {
            "stale cache (offline)"
        },
    ));
    if view.models.is_empty() {
        line(format_args!(
            "no models recorded; run aw model refresh to discover explicitly"
        ));
    } else {
        line(format_args!(
            "reference candidates and discovered metadata are not account permission grants"
        ));
    }
    for m in &view.models {
        let context = m
            .projected
            .context_tokens
            .map(|n| n.to_string())
            .unwrap_or_else(|| "?".into());
        let input = m
            .info
            .input_tokens
            .map_or_else(|| "?".into(), |n| n.to_string());
        let output = m
            .info
            .output_tokens
            .map(|n| n.to_string())
            .unwrap_or_else(|| "?".into());
        let price = m
            .pricing
            .as_ref()
            .map(|p| match p.origin {
                PriceOrigin::UserOverride => "endpoint price",
                PriceOrigin::ConnectionOverride => "connection price",
                PriceOrigin::ProviderReported => "provider-reported price",
            })
            .unwrap_or("unknown price");
        line(format_args!(
            "{}\tcontext {}\tinput {}\toutput {}\t{}\t{}",
            terminal::safe_text(&m.info.id),
            context,
            input,
            output,
            price,
            match m.info.origin {
                aw::catalog::ModelOrigin::BundledReference => "bundled reference",
                aw::catalog::ModelOrigin::Unlisted => "not listed",
                aw::catalog::ModelOrigin::Configured => "configured",
                aw::catalog::ModelOrigin::ProviderDiscovery => "provider-discovered",
            },
        ));
    }
}
fn print_single(name: &str, profile: &Profile, detail: &ModelDetail, scope: &Scope) -> Result<()> {
    let model = &detail.model;
    let info = &model.info;
    let policy = profile.explain_model(&info.id)?;
    if scope.json {
        println!(
            "{}",
            serde_json::json!({"profile":name,"endpoint":profile.base_url,"selection":detail,"policy":policy})
        );
        return Ok(());
    }
    println!(
        "{} · {} · {:?} / {:?}",
        terminal::safe_text(name),
        terminal::safe_text(&info.id),
        model.local.protocol,
        model.local.dialect
    );
    println!("source: {:?}", info.origin);
    println!(
        "discovery: {:?} · policy: {:?}",
        profile.discovery_mode(),
        model.policy_sources
    );
    if !policy.sources.is_empty() {
        println!("setting sources: {}", serde_json::json!(policy.sources));
    }
    if let Some(max) = policy.constraints.max_tokens {
        println!("output token ceiling: {max}");
    }
    if let Some([min, max]) = policy.constraints.temperature {
        println!("temperature range: {min}–{max}");
    }
    if !policy.overrides.is_empty() {
        println!(
            "permitted overrides: {}",
            serde_json::json!(policy.overrides)
        );
    }
    if !policy.inactive.is_empty() {
        println!(
            "inactive preferences in this scope: {}",
            serde_json::json!(policy.inactive)
        );
    }
    if let Some(date) = &info.reference_as_of {
        println!("reference as of: {date} (not verified for this account)");
    }
    if let Some(at) = detail.fetched_at {
        println!(
            "observed: {at} Unix seconds · {}",
            if detail.fresh == Some(true) {
                "fresh"
            } else {
                "stale"
            }
        );
    }
    let limit = |v: Option<u64>| v.map_or_else(|| "unknown".into(), |v| v.to_string());
    let flag = |v| match v {
        Some(true) => "yes",
        Some(false) => "no",
        None => "unknown",
    };
    let caps = model.projected;
    println!(
        "context: {} (source {}, local {}) · input: {} · max output: {}",
        limit(caps.context_tokens.map(u64::from)),
        limit(info.context_tokens),
        limit(model.local.capabilities.context_tokens.map(u64::from)),
        limit(info.input_tokens),
        limit(info.output_tokens)
    );
    println!(
        "projected: tools {} · thinking {} · image {} · audio {} · video {}",
        flag(caps.tools),
        flag(caps.thinking),
        flag(caps.image_input),
        flag(caps.audio_input),
        flag(caps.video_input)
    );
    println!(
        "local controls ({:?}): thinking {} · effort {:?} · native {:?}",
        model.local.option_source,
        flag(model.local.thinking),
        model.local.reasoning_effort,
        model.local.options
    );
    println!(
        "request limit: {} · temperature: {}",
        model
            .local
            .max_tokens
            .map_or_else(|| "provider default".into(), |v| v.to_string()),
        model
            .local
            .temperature
            .map_or_else(|| "provider default".into(), |v| v.to_string())
    );
    if info.facets != Default::default() {
        println!(
            "reported facets (null = unknown): {}",
            terminal::safe_text(&serde_json::json!(info.facets).to_string())
        );
    }
    print_rates(model.pricing.as_ref());
    Ok(())
}

fn print_rates(price: Option<&Pricing>) {
    if let Some(price) = price {
        println!(
            "rates: {} / {} microUSD per million input/output tokens ({:?})",
            price.input_micro_usd_per_mtok, price.output_micro_usd_per_mtok, price.origin
        );
    } else {
        println!("fixed token rates: unknown");
    }
    println!("Observations are not grants, route guarantees or invoices.");
}

fn print_unlisted_rate(
    name: &str,
    profile: &Profile,
    info: &ModelInfo,
    rate: &Pricing,
    json: bool,
) {
    if json {
        println!(
            "{}",
            serde_json::json!({
                "profile":name, "endpoint":profile.base_url, "policy":null,
                "selection":{
                    "info":info, "pricing":rate, "fetched_at":null, "fresh":null,
                    "local":null, "projected":null, "policy_sources":null
                }
            })
        );
    } else {
        println!(
            "{} · {} · unlisted · generation settings unavailable",
            terminal::safe_text(name),
            terminal::safe_text(&info.id)
        );
        print_rates(Some(rate));
    }
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| Error::Config("unable to create discovery runtime".into()))
}
pub(crate) fn run(command: Action) -> Result<u8> {
    match command {
        Action::List { scope, refresh } => {
            let (name, profile, cache) = profile(&scope)?;
            let view = if refresh {
                runtime()?.block_on(cache.refresh(&profile))?
            } else {
                cache.view(&profile)?
            };
            fmt_models(&name, &view, scope.json)?;
        }
        Action::Refresh { scope } => {
            let (name, profile, cache) = profile(&scope)?;
            let view = runtime()?.block_on(cache.refresh(&profile))?;
            fmt_models(&name, &view, scope.json)?;
        }
        Action::Show { model, scope } => {
            config::validate_model(&model)?;
            let (name, profile, cache) = profile(&scope)?;
            let item = cache.detail(&profile, &model)?
                .ok_or_else(|| Error::Config("model is not configured or in the cached catalog; explicitly refresh or enter it as a profile model".into()))?;
            print_single(&name, &profile, &item, &scope)?;
        }
        Action::Endpoints { model, scope } => {
            let (name, profile, _) = profile(&scope)?;
            let listing = runtime()?.block_on(aw::discovery::fetch_endpoints(&profile, &model))?;
            if scope.json {
                println!("{}", serde_json::json!({"profile":name, "listing":listing}));
            } else {
                println!(
                    "{} · {} · {} advertised variants (not route guarantees)",
                    terminal::safe_text(&name),
                    terminal::safe_text(&model),
                    listing.endpoints.len()
                );
                for entry in listing.endpoints {
                    println!(
                        "{} · {} · {} · context {} · {}",
                        terminal::safe_text(&entry.provider_name),
                        terminal::safe_text(&entry.name),
                        terminal::safe_text(entry.tag.as_deref().unwrap_or("unknown variant")),
                        entry
                            .context_tokens
                            .map_or_else(|| "unknown".into(), |n| n.to_string()),
                        terminal::safe_text(&serde_json::json!(entry.facets).to_string())
                    );
                }
            }
        }
        Action::Price { action } => match action {
            PriceAction::Show { model, scope } => {
                config::validate_model(&model)?;
                let (name, profile, cache) = profile(&scope)?;
                let item = match cache.detail(&profile, &model)? {
                    Some(item) => item,
                    None => {
                        let price = cache.price(&profile, &model)?;
                        let info = ModelInfo {
                            origin: aw::catalog::ModelOrigin::Unlisted,
                            ..ModelInfo::configured(model)
                        };
                        // An explicit price can outlive compatible generation defaults.
                        // Never substitute a contract or ignore a selection denial.
                        if let (Some(rate), Err(Error::Config(_))) =
                            (&price, profile.resolve_model(&info.id))
                        {
                            profile.inference_endpoint(&info.id)?;
                            print_unlisted_rate(&name, &profile, &info, rate, scope.json);
                            return Ok(0);
                        }
                        ModelDetail {
                            model: ModelView::new(&profile, info, price)?,
                            fetched_at: None,
                            fresh: None,
                        }
                    }
                };
                print_single(&name, &profile, &item, &scope)?;
            }
            PriceAction::Set {
                model,
                input,
                output,
                cache_read,
                cache_write,
                scope,
            } => {
                let (_, profile, cache) = profile(&scope)?;
                let price = Pricing {
                    input_micro_usd_per_mtok: parse_usd_per_mtok(&input)?,
                    output_micro_usd_per_mtok: parse_usd_per_mtok(&output)?,
                    cache_read_micro_usd_per_mtok: cache_read
                        .as_deref()
                        .map(parse_usd_per_mtok)
                        .transpose()?,
                    cache_write_micro_usd_per_mtok: cache_write
                        .as_deref()
                        .map(parse_usd_per_mtok)
                        .transpose()?,
                    origin: match scope.price_scope {
                        PriceScope::Connection => PriceOrigin::ConnectionOverride,
                        PriceScope::Endpoint => PriceOrigin::UserOverride,
                    },
                };
                cache.set_price(&profile, &model, price.clone())?;
                if scope.json {
                    println!(
                        "{}",
                        serde_json::json!({"model":model,"rate":price,"status":"user_override_saved"})
                    );
                } else {
                    println!(
                        "saved {:?} price for {} (not a provider invoice)",
                        scope.price_scope,
                        terminal::safe_text(&model)
                    );
                }
            }
            PriceAction::Remove { model, scope } => {
                let (_, profile, cache) = profile(&scope)?;
                cache.remove_price(&profile, &model)?;
                if scope.json {
                    println!(
                        "{}",
                        serde_json::json!({"model":model,"status":"user_override_removed"})
                    );
                } else {
                    println!(
                        "cleared {:?} override for {}",
                        scope.price_scope,
                        terminal::safe_text(&model)
                    );
                }
            }
            PriceAction::Estimate {
                model,
                input,
                output,
                cache_read,
                cache_write,
                write_1h,
                reasoning,
                input_images,
                web_searches,
                reported_usd,
                scope,
            } => {
                let (_, profile, cache) = profile(&scope)?;
                let mut usage = Breakdown::from_disjoint_tokens(
                    input,
                    output,
                    cache_read,
                    cache_write,
                    write_1h,
                    reasoning,
                )?;
                usage.input_images = Some(input_images);
                if input_images > 0 {
                    // A count of parts cannot establish their token breakdown.
                    usage.image_tokens = None;
                }
                usage.web_searches = Some(web_searches);
                let charge = reported_usd
                    .as_deref()
                    .map(|s| Charge::parse(Currency::Usd, s))
                    .transpose()?;
                let quote = cache.quote(&profile, &model)?;
                let at = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()
                    .map(|d| d.as_secs());
                let estimate = metering::estimate(quote.as_ref(), &usage, at);
                let amount = estimate.estimated_micro_usd();
                let comparison = charge.and_then(|c| estimate.compare(c, CreditPolicy::UsdOnly));
                if scope.json {
                    println!(
                        "{}",
                        serde_json::json!({
                            "model":model,"estimated_micro_usd":amount,"rate_origin":quote.as_ref().map(|q|&q.origin),
                            "observed_at":quote.as_ref().and_then(|q| q.observed_at),
                            "fresh":quote.as_ref().and_then(|q| at.and_then(|t|q.fresh_at(t))),
                            "evaluated_at":at, "usage":usage, "coverage":estimate, "supplied_charge":charge, "comparison":comparison,
                            "warning":"one-request estimate, not an invoice"
                        })
                    );
                } else {
                    match amount {
                        Some(n) => println!(
                            "{}: approximately {} microUSD (estimate, not billed cost)",
                            terminal::safe_text(&model),
                            n
                        ),
                        None => println!(
                            "{}: cost unknown · {:?} · priced subtotal: {}",
                            terminal::safe_text(&model),
                            estimate.gaps,
                            estimate
                                .subtotal_pico_usd
                                .map_or_else(|| "unknown".into(), |n| format!("{n} picoUSD"))
                        ),
                    }
                    if let Some(c) = charge {
                        println!(
                            "supplied: {} picoUSD · reported minus estimated: {}",
                            c.pico,
                            comparison.map_or_else(
                                || "not comparable".into(),
                                |v| format!("{} picoUSD", v.reported_minus_estimated_pico_usd)
                            )
                        );
                    }
                }
            }
        },
    }
    Ok(0)
}
