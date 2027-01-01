//! Read-only model metadata, private per-profile discovery cache, and explicit
//! user-priced USD token estimates. Descriptive metadata never grants a model,
//! account, tool, provider fallback, or permission to run network requests.
//!
//! Only an explicitly requested refresh or guided setup contacts a provider.
mod admission;
mod facets;
use crate::{
    config::{
        validate_model, Capabilities, DiscoveryMode, ModelContract, PolicySource, Profile,
        ProviderKind,
    },
    Error, Result,
};
pub use admission::AdmittedRequest;
pub use facets::{ModelFacets, RateRule, RateUnit, ReasoningInfo, ReportedRate, ReportedTariff};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

const PRICE_VERSION: u8 = 1;
const MODEL_VERSION: u8 = 2;
const CACHE_TTL_SECS: u64 = 24 * 60 * 60;
const MAX_CATALOG_BYTES: usize = 8 * 1024 * 1024;
const MAX_PRICE_BYTES: usize = 256 * 1024;
const MAX_ENTRIES: usize = 2048;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelOrigin {
    Unlisted,
    Configured,
    BundledReference,
    ProviderDiscovery,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriceOrigin {
    ProviderReported,
    /// Explicit shared rate for the selected destination and credential.
    UserOverride,
    /// Effective view only; on disk both user layers use the same rate format.
    ConnectionOverride,
}

/// All rate values are **micro-USD per one million tokens**, not floating-point
/// prices and not invoices. Nonexistent rates are truly unknown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pricing {
    pub input_micro_usd_per_mtok: u64,
    pub output_micro_usd_per_mtok: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_micro_usd_per_mtok: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_micro_usd_per_mtok: Option<u64>,
    pub origin: PriceOrigin,
}
impl Pricing {
    pub fn validate(&self) -> Result<()> {
        // $0 is valid; a huge number in a bogus endpoint response is not.
        for n in [
            Some(self.input_micro_usd_per_mtok),
            Some(self.output_micro_usd_per_mtok),
            self.cache_read_micro_usd_per_mtok,
            self.cache_write_micro_usd_per_mtok,
        ]
        .into_iter()
        .flatten()
        {
            if n > 100_000_000_000 {
                return Err(Error::Limit("model price exceeds $100k per million tokens"));
            }
        }
        Ok(())
    }
    /// Exact result is integer micro-USD; ambiguous cached-input accounting
    /// remains unknown rather than double-counting it as new prompt tokens.
    pub fn estimate_micro_usd(&self, ordinary_input: u64, output: u64) -> Option<u64> {
        self.estimate_with_cache_micro_usd(ordinary_input, output, 0, 0)
    }
    pub fn estimate_with_cache_micro_usd(
        &self,
        ordinary_input: u64,
        output: u64,
        cache_read: u64,
        cache_write: u64,
    ) -> Option<u64> {
        self.validate().ok()?;
        let usage = crate::metering::Breakdown::from_disjoint_tokens(
            ordinary_input,
            output,
            cache_read,
            cache_write,
            0,
            0,
        )
        .ok()?;
        ReportedTariff::from(self)
            .estimate(&usage, None)
            .estimated_micro_usd()
    }
}

/// Decimal USD per million tokens -> integer microUSD per million tokens.
/// Neither floats nor scientific notation are accepted; excess precision
/// is refused rather than silently rounded or truncated.
pub fn parse_usd_per_mtok(input: &str) -> Result<u64> {
    parse_scaled_decimal(input, 6)
}
/// USD per token (as returned by some provider catalogs), converted to
/// microUSD per million tokens exactly (scale 10^12).
pub(crate) fn parse_usd_per_token(input: &str) -> Result<u64> {
    crate::metering::parse_pico(input)
        .filter(|v| *v <= 100_000_000_000)
        .ok_or(Error::Limit(
            "token rate outside supported precision or range",
        ))
}
fn parse_scaled_decimal(input: &str, decimals: usize) -> Result<u64> {
    let (whole, fractional) = input.split_once('.').unwrap_or((input, ""));
    if whole.is_empty()
        || (input.contains('.') && fractional.is_empty())
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || !fractional.bytes().all(|b| b.is_ascii_digit())
        || fractional.len() > decimals
        || input.len() > 32
    {
        return Err(Error::Config(
            "price must be a nonnegative plain decimal with bounded precision".into(),
        ));
    }
    let scale = 10_u64.pow(decimals as u32);
    let w = whole
        .parse::<u64>()
        .map_err(|_| Error::Limit("price exceeds numeric bounds"))?;
    let fractional = if fractional.is_empty() {
        0
    } else {
        fractional
            .parse::<u64>()
            .map_err(|_| Error::Limit("price fraction exceeds numeric bounds"))?
    };
    let amount = w
        .checked_mul(scale)
        .and_then(|n| {
            n.checked_add(
                fractional.checked_mul(10_u64.pow((decimals - fractional_digits(input)) as u32))?,
            )
        })
        .ok_or(Error::Limit("price overflows integer rate precision"))?;
    if amount > 100_000_000_000 {
        return Err(Error::Limit("model price exceeds $100k per million tokens"));
    }
    Ok(amount)
}
fn fractional_digits(input: &str) -> usize {
    input.split_once('.').map_or(0, |(_, s)| s.len())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelInfo {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_as_of: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_tools: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_thinking: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifecycle: Option<String>,
    #[serde(default, skip_serializing_if = "ModelFacets::empty")]
    pub facets: ModelFacets,
    pub origin: ModelOrigin,
}
impl ModelInfo {
    pub fn configured(id: String) -> Self {
        Self {
            id,
            display_name: None,
            reference_as_of: None,
            input_tokens: None,
            output_tokens: None,
            context_tokens: None,
            supports_tools: None,
            supports_thinking: None,
            lifecycle: None,
            facets: ModelFacets::default(),
            origin: ModelOrigin::Configured,
        }
    }
    pub fn validate(&self) -> Result<()> {
        validate_model(&self.id)?;
        if self.reference_as_of.as_deref().is_some_and(|d| {
            d.len() != 10
                || !d.bytes().enumerate().all(|(i, b)| {
                    if i == 4 || i == 7 {
                        b == b'-'
                    } else {
                        b.is_ascii_digit()
                    }
                })
        }) {
            return Err(Error::Config("invalid model reference-as-of date".into()));
        }
        if self
            .display_name
            .as_deref()
            .is_some_and(|v| v.len() > 256 || v.chars().any(char::is_control))
        {
            return Err(Error::Limit("model display name invalid"));
        }
        for limit in [self.input_tokens, self.output_tokens, self.context_tokens]
            .into_iter()
            .flatten()
        {
            if limit == 0 || limit > 1_000_000_000 {
                return Err(Error::Limit("model token limit outside supported range"));
            }
        }
        if self
            .lifecycle
            .as_deref()
            .is_some_and(|v| !matches!(v, "active" | "deprecated" | "retired"))
        {
            return Err(Error::Config("model lifecycle unsupported".into()));
        }
        self.facets.validate()
    }

    pub fn token_pricing(&self) -> Option<Pricing> {
        self.facets.tariff.as_ref()?.token_pricing()
    }

    pub fn observed_capabilities(&self) -> Capabilities {
        let input = |kind: &str| {
            self.facets
                .input_modalities
                .as_ref()
                .map(|list| list.iter().any(|s| s == kind))
        };
        Capabilities {
            tools: self
                .supports_tools
                .into_iter()
                .chain(self.facets.parameter("tools"))
                .min(),
            thinking: self.supports_thinking,
            context_tokens: self.context_tokens.and_then(|n| n.try_into().ok()),
            image_input: input("image"),
            audio_input: input("audio"),
            video_input: input("video"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogSnapshot {
    pub version: u8,
    pub kind: ProviderKind,
    pub base_url: String,
    /// Salted key verifier. Never contains an API key or a raw unkeyed token digest.
    pub credential_tag: String,
    pub salt_hex: String,
    pub fetched_at: u64,
    pub models: Vec<ModelInfo>,
}
pub(crate) fn fresh_at(fetched_at: u64, now: u64) -> bool {
    now.checked_sub(fetched_at)
        .is_some_and(|age| age <= CACHE_TTL_SECS)
}

impl CatalogSnapshot {
    pub fn fresh(&self, now: u64) -> bool {
        fresh_at(self.fetched_at, now)
    }
    // A fresh snapshot can have no matches. That is not a cache miss.
    fn scoped(mut self, profile: &Profile) -> Self {
        self.models.retain(|info| {
            profile.model_allowed(&info.id) && profile.inference_model(&info.id).is_ok()
        });
        self
    }
    fn validate(&self) -> Result<()> {
        if self.version != MODEL_VERSION
            || self.models.is_empty()
            || self.models.len() > MAX_ENTRIES
            || self.salt_hex.len() != 64
            || self.credential_tag.len() != 64
            || !self.salt_hex.bytes().all(|b| b.is_ascii_hexdigit())
            || !self.credential_tag.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(Error::Config(
                "invalid or incompatible saved model catalog".into(),
            ));
        }
        let mut ids = std::collections::BTreeSet::new();
        for m in &self.models {
            m.validate()?;
            if m.origin != ModelOrigin::ProviderDiscovery {
                return Err(Error::Config(
                    "only provider observations belong in the discovery cache".into(),
                ));
            }
            if !ids.insert(&m.id) {
                return Err(Error::Config("duplicate model IDs in saved catalog".into()));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PriceOverrides {
    version: u8,
    kind: ProviderKind,
    base_url: String,
    /// A private salted verifier for the exact selected account credential.
    credential_tag: String,
    salt_hex: String,
    models: BTreeMap<String, Pricing>,
}
impl PriceOverrides {
    fn fresh(kind: ProviderKind, base_url: String) -> Self {
        Self {
            version: PRICE_VERSION,
            kind,
            base_url,
            credential_tag: String::new(),
            salt_hex: String::new(),
            models: BTreeMap::new(),
        }
    }
    fn validate(&self) -> Result<()> {
        if self.version != PRICE_VERSION
            || self.models.len() > MAX_ENTRIES
            || (self.salt_hex.len() != 64 || self.credential_tag.len() != 64)
                && (!self.models.is_empty()
                    || !self.salt_hex.is_empty()
                    || !self.credential_tag.is_empty())
        {
            return Err(Error::Config("invalid price override store".into()));
        }
        for (id, price) in &self.models {
            validate_model(id)?;
            price.validate()?;
            if price.origin != PriceOrigin::UserOverride {
                return Err(Error::Denied(
                    "price override must be labelled user_override",
                ));
            }
        }
        Ok(())
    }
}

pub(crate) fn now() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Config("clock predates Unix epoch".into()))?
        .as_secs())
}
pub(crate) fn credential(profile: &Profile) -> Result<Zeroizing<Vec<u8>>> {
    if profile.oauth_connector.is_some() {
        return Err(Error::Denied(
            "generic model discovery cannot reuse a subscription/OAuth credential",
        ));
    }
    if let Some(key) = &profile.api_key_id {
        return Ok(Zeroizing::new(key.resolve(profile)?.as_bytes().to_vec()));
    }
    if let Some(env) = &profile.api_key_env {
        let text = std::env::var(env).map_err(|_| {
            Error::Config(format!(
                "selected API credential {env} is unavailable for catalog cache"
            ))
        })?;
        if text.is_empty() || text.len() > 65_536 || text.contains(['\r', '\n']) {
            return Err(Error::Config("selected API credential invalid".into()));
        }
        Ok(Zeroizing::new(text.into_bytes()))
    } else {
        Ok(Zeroizing::new(Vec::new()))
    }
}
fn salted_tag(salt: &[u8], secret: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(b"aw-model-catalog-secret-v1");
    h.update(salt);
    h.update(secret);
    format!("{:x}", h.finalize())
}
fn decode_salt(value: &str) -> Result<[u8; 32]> {
    let bytes = value.as_bytes();
    if bytes.len() != 64 {
        return Err(Error::Config("invalid catalog salt".into()));
    }
    let mut salt = [0; 32];
    for (i, destination) in salt.iter_mut().enumerate() {
        let hi = (bytes[2 * i] as char)
            .to_digit(16)
            .ok_or(Error::Config("invalid salt encoding".into()))?;
        let lo = (bytes[2 * i + 1] as char)
            .to_digit(16)
            .ok_or(Error::Config("invalid salt encoding".into()))?;
        *destination = ((hi << 4) | lo) as u8;
    }
    Ok(salt)
}
fn fresh_salt() -> Result<[u8; 32]> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| Error::Denied("no secure entropy to scope model-cache credential"))?;
    Ok(bytes)
}
fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0xf) as usize] as char);
    }
    out
}
pub fn default_cache_dir() -> Result<PathBuf> {
    let base = if let Some(cache) = std::env::var_os("XDG_CACHE_HOME") {
        let p = PathBuf::from(cache);
        if !p.is_absolute() {
            return Err(Error::Config(
                "XDG_CACHE_HOME must be an absolute path".into(),
            ));
        }
        p
    } else {
        PathBuf::from(std::env::var_os("HOME").ok_or(Error::Config(
            "set HOME or XDG_CACHE_HOME for model discovery cache".into(),
        ))?)
        .join(".cache")
    };
    Ok(base.join("abird/aw/model-catalog"))
}
fn profile_key(profile: &Profile) -> String {
    let mut h = Sha256::new();
    h.update(b"aw-model-provider-endpoint-v1");
    h.update(profile.kind.label().as_bytes());
    h.update([0]);
    h.update(profile.base_url.as_bytes());
    h.update([0]);
    h.update(profile.api_key_env.as_deref().unwrap_or("").as_bytes());
    if let Some(key) = &profile.api_key_id {
        h.update(b"stored:");
        h.update(key.id.as_bytes());
    }
    h.update([0]);
    h.update(profile.oauth_connector.as_deref().unwrap_or("").as_bytes());
    hex(&h.finalize())
}

/// Lazy, user-local metadata cache. Does not create directories or call a
/// provider merely by being constructed or read on a cache miss.
#[derive(Clone, Debug)]
pub struct Cache {
    root: PathBuf,
    connection: Option<String>,
}
impl Cache {
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            connection: None,
        }
    }
    pub fn default_user() -> Result<Self> {
        Ok(Self::at(default_cache_dir()?))
    }
    /// Scope user price writes to one named connection. Reads prefer that
    /// layer over endpoint defaults. Neither layer changes discovery identity.
    pub fn for_connection(mut self, name: &str) -> Result<Self> {
        crate::config::validate_profile_name(name)?;
        self.connection = Some(name.to_owned());
        Ok(self)
    }

    fn price_path(&self, profile: &Profile) -> PathBuf {
        match &self.connection {
            Some(name) => self.path(
                profile,
                &format!(
                    "connection-{:x}.prices.json",
                    Sha256::digest(name.as_bytes())
                ),
            ),
            None => self.path(profile, "prices.json"),
        }
    }
    fn path(&self, profile: &Profile, suffix: &str) -> PathBuf {
        self.root
            .join(format!("{}.{}", profile_key(profile), suffix))
    }
    fn read_bytes(&self, path: &Path, max: usize) -> Result<Option<Vec<u8>>> {
        match std::fs::symlink_metadata(&self.root) {
            Ok(_) => aw_platform::ensure_private_dir(&self.root)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        }
        let file = match aw_platform::open_private_existing(path, false) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let mut body = Vec::new();
        file.take((max + 1) as u64).read_to_end(&mut body)?;
        if body.len() > max {
            return Err(Error::Limit("model metadata file exceeds size limit"));
        }
        Ok(Some(body))
    }
    pub fn load(&self, profile: &Profile) -> Result<Option<CatalogSnapshot>> {
        profile.validate()?;
        if profile.discovery_mode() == DiscoveryMode::Manual {
            return Ok(None);
        }
        let path = self.path(profile, "models-v2.json");
        let Some(bytes) = self.read_bytes(&path, MAX_CATALOG_BYTES)? else {
            return Ok(None);
        };
        let data: CatalogSnapshot = serde_json::from_slice(&bytes)
            .map_err(|_| Error::Config("invalid model catalog cache JSON".into()))?;
        data.validate()?;
        let secret = match credential(profile) {
            Ok(secret) => secret,
            // Offline listings may still show configured models when the
            // selected account key is unavailable, but NEVER cached names
            // admitted under a different key.
            Err(Error::Config(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        let salt = decode_salt(&data.salt_hex)?;
        if data.kind != profile.kind
            || data.base_url != profile.base_url
            || data.credential_tag != salted_tag(&salt, &secret)
        {
            return Ok(None);
        }
        Ok(Some(data.scoped(profile)))
    }
    fn write(&self, path: &Path, body: &[u8]) -> Result<()> {
        aw_platform::ensure_private_dir(&self.root)?;
        aw_platform::atomic_write_user_metadata(path, body)?;
        Ok(())
    }
    /// Store a complete provider observation; return only the scoped listing.
    pub fn store(
        &self,
        profile: &Profile,
        models: Vec<ModelInfo>,
        at: u64,
    ) -> Result<CatalogSnapshot> {
        profile.validate()?;
        if profile.discovery_mode() == DiscoveryMode::Manual {
            return Err(Error::Denied("manual discovery disables the model cache"));
        }
        let secret = credential(profile)?;
        self.store_with_selected_key(profile, models, at, &secret)
    }
    fn store_with_selected_key(
        &self,
        profile: &Profile,
        models: Vec<ModelInfo>,
        at: u64,
        secret: &[u8],
    ) -> Result<CatalogSnapshot> {
        let salt = fresh_salt()?;
        let snapshot = CatalogSnapshot {
            version: MODEL_VERSION,
            kind: profile.kind,
            base_url: profile.base_url.clone(),
            credential_tag: salted_tag(&salt, secret),
            salt_hex: hex(&salt),
            fetched_at: at,
            models,
        };
        snapshot.validate()?;
        let body = serde_json::to_vec(&snapshot)
            .map_err(|_| Error::Config("cannot serialize model catalog".into()))?;
        if body.len() > MAX_CATALOG_BYTES {
            return Err(Error::Limit("model catalog exceeds cache capacity"));
        }
        self.write(&self.path(profile, "models-v2.json"), &body)?;
        Ok(snapshot.scoped(profile))
    }
    fn load_prices(&self, profile: &Profile) -> Result<PriceOverrides> {
        profile.validate()?;
        let path = self.price_path(profile);
        let Some(body) = self.read_bytes(&path, MAX_PRICE_BYTES)? else {
            return Ok(PriceOverrides::fresh(
                profile.kind,
                profile.base_url.clone(),
            ));
        };
        let data: PriceOverrides = serde_json::from_slice(&body)
            .map_err(|_| Error::Config("invalid model price overrides JSON".into()))?;
        data.validate()?;
        if data.kind != profile.kind || data.base_url != profile.base_url {
            return Err(Error::Denied(
                "price overrides bound to another provider destination",
            ));
        }
        let selected = match credential(profile) {
            Ok(value) => value,
            Err(Error::Config(_)) => {
                return Ok(PriceOverrides::fresh(
                    profile.kind,
                    profile.base_url.clone(),
                ))
            }
            Err(error) => return Err(error),
        };
        if data.salt_hex.is_empty() && data.credential_tag.is_empty() {
            return Ok(data);
        }
        if data.credential_tag != salted_tag(&decode_salt(&data.salt_hex)?, &selected) {
            return Ok(PriceOverrides::fresh(
                profile.kind,
                profile.base_url.clone(),
            ));
        }
        Ok(data)
    }
    fn effective_prices(&self, profile: &Profile) -> Result<BTreeMap<String, Pricing>> {
        let mut prices = Self::at(&self.root).load_prices(profile)?.models;
        if self.connection.is_some() {
            for (model, mut price) in self.load_prices(profile)?.models {
                price.origin = PriceOrigin::ConnectionOverride;
                prices.insert(model, price);
            }
        }
        Ok(prices)
    }
    pub fn price(&self, profile: &Profile, model: &str) -> Result<Option<Pricing>> {
        validate_model(model)?;
        Ok(self.effective_prices(profile)?.remove(model))
    }
    pub fn set_price(&self, profile: &Profile, model: &str, mut price: Pricing) -> Result<()> {
        validate_model(model)?;
        price.origin = PriceOrigin::UserOverride;
        price.validate()?;
        self.mutate_prices(profile, |data| {
            if !data.models.contains_key(model) && data.models.len() >= MAX_ENTRIES {
                return Err(Error::Limit("too many model price overrides"));
            }
            data.models.insert(model.into(), price);
            Ok(())
        })
    }
    pub fn remove_price(&self, profile: &Profile, model: &str) -> Result<()> {
        validate_model(model)?;
        self.mutate_prices(profile, |data| {
            data.models.remove(model);
            Ok(())
        })
    }
    fn mutate_prices(
        &self,
        profile: &Profile,
        change: impl FnOnce(&mut PriceOverrides) -> Result<()>,
    ) -> Result<()> {
        let path = self.price_path(profile);
        aw_platform::ensure_private_dir(&self.root)?;
        let lock = aw_platform::open_user_metadata_lock(&path.with_extension("prices.lock"))?;
        lock.lock_exclusive()?;
        let secret = credential(profile)?;
        let mut prices = self.load_prices(profile)?;
        change(&mut prices)?;
        if prices.credential_tag.is_empty() {
            let salt = fresh_salt()?;
            prices.salt_hex = hex(&salt);
            prices.credential_tag = salted_tag(&salt, &secret);
        }
        prices.validate()?;
        let data = serde_json::to_vec(&prices)
            .map_err(|_| Error::Config("invalid model price overrides".into()))?;
        if data.len() > MAX_PRICE_BYTES {
            return Err(Error::Limit("model price overrides too large"));
        }
        self.write(&path, &data)?;
        drop(lock);
        Ok(())
    }
}

/// Configured IDs only, independent of cache location, prices and credentials.
#[cfg(feature = "http")]
pub(crate) fn manual_models(profile: &Profile) -> Result<Vec<String>> {
    profile.validate()?;
    Ok(configured_ids(profile))
}

/// Configured candidates for offline listings and completion fallback.
/// Preserve exact IDs. This neither validates settings nor grants access.
pub fn configured_ids(profile: &Profile) -> Vec<String> {
    let mut ids: Vec<String> = match profile.catalog_override() {
        Some(ids) => ids
            .iter()
            .filter(|id| profile.model_allowed(id))
            .cloned()
            .collect(),
        None => profile.effective_models().into_iter().collect(),
    };
    ids.retain(|id| profile.inference_model(id).is_ok());
    ids
}

/// Small dated reference snapshots for first-use/offline discovery. This is
/// *never* account availability or an inference allowlist, and has no price.
/// Provider discovery supersedes it when the user explicitly connects.
fn bundled_reference(profile: &Profile) -> Vec<ModelInfo> {
    type ReferenceRow = (&'static str, Option<u64>, Option<u64>, Option<bool>);
    let models: &[ReferenceRow] = match (profile.kind, profile.base_url.trim_end_matches('/')) {
        (ProviderKind::Openai | ProviderKind::OpenaiResponses, "https://api.openai.com/v1") => &[
            ("gpt-6-astra", None, Some(128_000), Some(true)),
            ("gpt-6.1-sol", None, Some(128_000), Some(true)),
            ("gpt-6-luna", None, Some(128_000), Some(true)),
        ],
        (ProviderKind::Anthropic, "https://api.anthropic.com/v1") => &[
            (
                "claude-fable-5-1",
                Some(1_000_000),
                Some(128_000),
                Some(true),
            ),
            (
                "claude-opus-5-5",
                Some(1_000_000),
                Some(128_000),
                Some(true),
            ),
            (
                "claude-sonnet-5-5",
                Some(1_000_000),
                Some(128_000),
                Some(true),
            ),
            (
                "claude-haiku-5-5",
                Some(1_000_000),
                Some(128_000),
                Some(true),
            ),
        ],
        (ProviderKind::Gemini, "https://generativelanguage.googleapis.com/v1beta") => &[
            ("gemini-3.8-flash", None, None, Some(true)),
            ("gemini-3.7-flash", None, None, Some(true)),
        ],
        _ => &[],
    };
    models
        .iter()
        .filter(|(id, ..)| profile.model_allowed(id))
        .map(|(id, context, output, thinking)| {
            let mut info = ModelInfo::configured((*id).into());
            info.origin = ModelOrigin::BundledReference;
            info.reference_as_of = Some("2026-10-09".into());
            info.context_tokens = *context;
            info.output_tokens = *output;
            info.supports_thinking = *thinking;
            info
        })
        .collect()
}

/// Keep the original observation, the locally enforceable contract and the
/// combined display projection distinct. Only the local contract feeds dispatch.
#[derive(Clone, Debug, Serialize)]
pub struct ModelView {
    pub info: ModelInfo,
    pub local: ModelContract,
    pub projected: Capabilities,
    pub policy_sources: Vec<PolicySource>,
    pub pricing: Option<Pricing>,
}

impl ModelView {
    pub fn new(profile: &Profile, info: ModelInfo, price: Option<Pricing>) -> Result<Self> {
        info.validate()?;
        if profile.discovery_mode() == DiscoveryMode::Manual
            && matches!(
                info.origin,
                ModelOrigin::BundledReference | ModelOrigin::ProviderDiscovery
            )
        {
            return Err(Error::Denied(
                "manual discovery disables model observations",
            ));
        }
        let local = profile.resolve_model(&info.id)?;
        let projected = profile.project_capabilities(&info.id, info.observed_capabilities());
        let policy_sources = profile.policy_sources(&info.id);
        let pricing = price.or_else(|| info.token_pricing());
        Ok(Self {
            info,
            local,
            projected,
            policy_sources,
            pricing,
        })
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ModelDetail {
    #[serde(flatten)]
    pub model: ModelView,
    pub fetched_at: Option<u64>,
    pub fresh: Option<bool>,
}

#[derive(Clone, Debug, Serialize)]
pub struct View {
    pub provider: String,
    pub endpoint: String,
    pub fetched_at: Option<u64>,
    pub fresh: bool,
    pub models: Vec<ModelView>,
}
impl View {
    fn merge(
        profile: &Profile,
        snapshot: Option<CatalogSnapshot>,
        prices: &BTreeMap<String, Pricing>,
        now: u64,
        only: Option<&str>,
    ) -> Result<Self> {
        let mut models = BTreeMap::<String, ModelInfo>::new();
        let observations = profile.discovery_mode() != DiscoveryMode::Manual;
        let snapshot = snapshot.filter(|_| observations);
        if observations {
            for info in bundled_reference(profile) {
                models.insert(info.id.clone(), info);
            }
        }
        for id in configured_ids(profile) {
            models
                .entry(id.clone())
                .or_insert_with(|| ModelInfo::configured(id));
        }
        let fetched_at = snapshot.as_ref().map(|s| s.fetched_at);
        let fresh = snapshot.as_ref().is_some_and(|s| s.fresh(now));
        if let Some(s) = snapshot {
            for item in s.models {
                models.insert(item.id.clone(), item);
            }
        }
        let models = models
            .into_values()
            // A valid setting for one model may not apply to its catalog siblings.
            .filter(|info| only.is_none_or(|id| info.id == id))
            .map(|info| {
                let price = prices.get(&info.id).cloned();
                ModelView::new(profile, info, price)
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            provider: profile.kind.label().into(),
            endpoint: profile.base_url.clone(),
            fetched_at,
            fresh,
            models,
        })
    }
}
/// Private verifier for an observation or rate card, not an account grant.
#[derive(Clone)]
#[cfg_attr(not(any(test, feature = "http")), allow(dead_code))]
struct CredentialCheck {
    salt: [u8; 32],
    tag: String,
}

impl CredentialCheck {
    fn new(salt: &str, tag: String) -> Result<Self> {
        Ok(Self {
            salt: decode_salt(salt)?,
            tag,
        })
    }

    #[cfg(any(test, feature = "http"))]
    fn matches(&self, key: Option<&str>) -> bool {
        self.tag == salted_tag(&self.salt, key.unwrap_or_default().as_bytes())
    }
}

#[derive(Clone)]
#[cfg_attr(not(any(test, feature = "http")), allow(dead_code))]
pub(crate) struct PinnedQuote {
    quote: crate::metering::Quote,
    destination: String,
    credential: CredentialCheck,
}

#[cfg(any(test, feature = "http"))]
impl PinnedQuote {
    pub(crate) fn for_request(
        &self,
        destination: &str,
        key: Option<&str>,
    ) -> Option<crate::metering::Quote> {
        let same = self.destination == destination && self.credential.matches(key);
        same.then(|| self.quote.clone())
    }
}

impl Cache {
    /// Select a whole rate card. Do not fill gaps in an override from a
    /// different source or claim that a price-only entry is an available model.
    pub fn quote(&self, profile: &Profile, model: &str) -> Result<Option<crate::metering::Quote>> {
        Ok(self.pinned_quote(profile, model)?.map(|p| p.quote))
    }

    pub(crate) fn pinned_quote(
        &self,
        profile: &Profile,
        model: &str,
    ) -> Result<Option<PinnedQuote>> {
        use crate::metering::Quote;
        validate_model(model)?;
        let destination = crate::config::destination_fingerprint(profile)?;
        let shared = Self::at(&self.root);
        for source in self
            .connection
            .as_ref()
            .map(|_| self)
            .into_iter()
            .chain([&shared])
        {
            let mut layer = source.load_prices(profile)?;
            if let Some(rate) = layer.models.remove(model) {
                let origin = if source.connection.is_some() {
                    PriceOrigin::ConnectionOverride
                } else {
                    PriceOrigin::UserOverride
                };
                return Ok(Some(PinnedQuote {
                    quote: Quote {
                        model: model.into(),
                        origin,
                        observed_at: None,
                        tariff: (&rate).into(),
                    },
                    destination,
                    credential: CredentialCheck::new(&layer.salt_hex, layer.credential_tag)?,
                }));
            }
        }
        if !profile.model_allowed(model) {
            return Ok(None);
        }
        let Some(snapshot) = self.load(profile)? else {
            return Ok(None);
        };
        let Some(tariff) = snapshot
            .models
            .into_iter()
            .find(|m| m.id == model)
            .and_then(|m| m.facets.tariff)
        else {
            return Ok(None);
        };
        Ok(Some(PinnedQuote {
            quote: Quote {
                model: model.into(),
                origin: PriceOrigin::ProviderReported,
                observed_at: Some(snapshot.fetched_at),
                tariff,
            },
            destination,
            credential: CredentialCheck::new(&snapshot.salt_hex, snapshot.credential_tag)?,
        }))
    }

    fn project(
        &self,
        profile: &Profile,
        snapshot: Option<CatalogSnapshot>,
        only: Option<&str>,
    ) -> Result<View> {
        let prices = self.effective_prices(profile)?;
        View::merge(profile, snapshot, &prices, now()?, only)
    }

    pub fn view(&self, profile: &Profile) -> Result<View> {
        self.project(profile, self.load(profile)?, None)
    }
    /// Offline only. Freshness pertains to this observation, not a bundled
    /// reference, a local override or some other model in the same listing.
    pub fn detail(&self, profile: &Profile, id: &str) -> Result<Option<ModelDetail>> {
        validate_model(id)?;
        if !profile.model_allowed(id) {
            return Ok(None);
        }
        let view = self.project(profile, self.load(profile)?, Some(id))?;
        Ok(view.models.into_iter().next().map(|model| {
            let fetched_at = view
                .fetched_at
                .filter(|_| model.info.origin == ModelOrigin::ProviderDiscovery);
            ModelDetail {
                model,
                fetched_at,
                fresh: fetched_at.map(|_| view.fresh),
            }
        }))
    }

    #[cfg(feature = "http")]
    async fn refresh_snapshot(&self, profile: &Profile) -> Result<CatalogSnapshot> {
        crate::discovery::require_online(profile)?;
        let secret = credential(profile)?;
        let models = crate::discovery::fetch_catalog_raw(profile, &secret).await?;
        self.store_with_selected_key(profile, models, now()?, &secret)
    }
    /// Save validated observations before applying local settings and prices.
    /// A listing error does not roll back the new snapshot.
    #[cfg(feature = "http")]
    pub async fn refresh(&self, profile: &Profile) -> Result<View> {
        let saved = self.refresh_snapshot(profile).await?;
        self.project(profile, Some(saved), None)
            .map_err(|error| match error {
                Error::Config(reason) => Error::Config(format!(
                    "model catalog saved; cannot build local listing: {reason}"
                )),
                other => other,
            })
    }
    /// Explicit connection check: no stale, configured or bundled substitutes.
    #[cfg(feature = "http")]
    pub async fn refresh_models(&self, profile: &Profile) -> Result<Vec<String>> {
        let snapshot = self.refresh_snapshot(profile).await?;
        Ok(snapshot.models.into_iter().map(|item| item.id).collect())
    }

    #[cfg(feature = "http")]
    pub async fn for_setup(&self, profile: &Profile) -> Result<Vec<String>> {
        let mode = profile.discovery_mode();
        if mode == DiscoveryMode::Manual {
            return manual_models(profile);
        }
        // Never suggest stale observations or bundled IDs as account models.
        let snapshot = match self.load(profile)? {
            Some(snapshot) if snapshot.fresh(now()?) => snapshot,
            _ if mode == DiscoveryMode::Cached => return Ok(Vec::new()),
            _ => self.refresh_snapshot(profile).await?,
        };
        Ok(snapshot.models.into_iter().map(|item| item.id).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temp_dir(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "aw-model-catalog-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        root
    }
    #[test]
    fn admitted_request_needs_fresh_scoped_evidence_and_an_unchanged_contract() -> Result<()> {
        use crate::config::{Dialect, ReasoningEffort, RequestOptions};
        use aw_agent_core::TurnOptions;

        let root = temp_dir("admit");
        let cache = Cache::at(&root);
        let mut profile = Profile::for_endpoint(ProviderKind::Openai, "https://one.invalid/v1");
        profile.model = Some("configured".into());
        profile.policy.discovery = Some(DiscoveryMode::Cached);
        let exact = profile.policy.models.entry("exact".into()).or_default();
        exact.constraints.max_tokens = Some(1024);
        let mut info = ModelInfo::configured("exact".into());
        info.origin = ModelOrigin::ProviderDiscovery;
        info.supports_thinking = Some(false);
        info.supports_tools = Some(false);
        let at = now()?;
        let admit = || cache.admit_request(&profile, "exact", RequestOptions::default());
        for timestamp in [at - CACHE_TTL_SECS - 1, at + 3600] {
            cache.store(&profile, vec![info.clone()], timestamp)?;
            assert!(admit().is_err());
        }
        cache.store(&profile, vec![info.clone()], at)?;
        assert!(cache
            .admit_request(&profile, "configured", RequestOptions::default())
            .is_err());
        assert!(cache
            .admit_request(
                &profile,
                "exact",
                RequestOptions {
                    reasoning_effort: Some(ReasoningEffort::High),
                    ..Default::default()
                }
            )
            .is_err());
        let selected = admit()?;
        assert_eq!(selected.fetched_at(), at);
        assert_eq!(selected.contract().capabilities.tools, Some(false));
        assert_eq!(profile.resolve_capabilities("exact").tools, None);
        assert_eq!(selected.contract().max_tokens, Some(1024));

        // A typed list narrows new admissions, not a prior selection or the local cap.
        info.supports_tools = Some(true);
        info.facets.supported_parameters = Some(vec!["tools".into()]);
        cache.store(&profile, vec![info], at)?;
        let detail = cache.detail(&profile, "exact")?.unwrap();
        assert_eq!(detail.model.local.max_tokens, Some(1024));
        assert!(matches!(
            admit(),
            Err(Error::Unavailable("selected model rejects max_tokens"))
        ));
        let options = TurnOptions::default().with_generation(selected);
        profile.validate_model_options("exact", &options)?;
        assert!(profile.validate_model_options("other", &options).is_err());
        let mut changed = profile.clone();
        changed.base_url = "https://two.invalid/v1".into();
        assert!(changed.validate_model_options("exact", &options).is_err());
        let mut changed = profile.clone();
        changed.dialect = Some(Dialect::Openrouter);
        assert!(changed.validate_model_options("exact", &options).is_err());
        profile.policy.discovery = Some(DiscoveryMode::Manual);
        assert!(profile.validate_model_options("exact", &options).is_err());
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn private_salted_account_cache_fences_key_changes_and_offline_metadata() {
        let root = temp_dir("secret");
        const ENV: &str = "AW_R4_CATALOG_TEST_TOKEN_SECRET";
        let cache = Cache::at(&root);
        let mut p = crate::config::builtins().remove("gemini").unwrap();
        p.base_url = "https://account.invalid/v1beta".into();
        p.api_key_env = Some(ENV.into());
        p.model = Some("gemini-test".into());
        std::env::remove_var(ENV);
        let offline = cache.view(&p).unwrap();
        assert_eq!(offline.models.len(), 1);
        assert_eq!(offline.models[0].info.id, "gemini-test");
        assert!(
            !root.exists(),
            "listing on a cache miss must not create files"
        );
        std::env::set_var(ENV, "PRIVATE-FIXTURE-KEY-1");
        let mut item = ModelInfo::configured("gemini-test".into());
        item.origin = ModelOrigin::ProviderDiscovery;
        item.input_tokens = Some(1_000_000);
        item.output_tokens = Some(65_536);
        let at = now().unwrap();
        let saved = cache.store(&p, vec![item.clone()], at).unwrap();
        assert!(saved.fresh(at));
        assert!(!saved.fresh(at + CACHE_TTL_SECS + 1));
        let stored = std::fs::read_to_string(cache.path(&p, "models-v2.json")).unwrap();
        for forbidden in ["PRIVATE-FIXTURE-KEY-1", "GEMINI_API_KEY"] {
            assert!(
                !stored.contains(forbidden),
                "{forbidden} leaked into saved cache"
            );
        }
        assert_eq!(
            cache.view(&p).unwrap().models[0].info.input_tokens,
            Some(1_000_000)
        );
        std::env::set_var(ENV, "PRIVATE-FIXTURE-KEY-2");
        assert!(
            cache.load(&p).unwrap().is_none(),
            "another payer must not inherit cached account models"
        );
        let changed = cache.view(&p).unwrap();
        assert_eq!(changed.models.len(), 1);
        assert_eq!(changed.models[0].info.input_tokens, None);
        std::env::remove_var(ENV);
        assert!(cache.load(&p).unwrap().is_none());
        std::env::set_var(ENV, "PRIVATE-FIXTURE-KEY-1");
        assert!(cache.load(&p).unwrap().is_some());
        let mut duplicate = item.clone();
        duplicate.display_name = Some("another".into());
        assert!(cache.store(&p, vec![item, duplicate], at).is_err());
        let mut other = p.clone();
        other.base_url = "https://other.invalid/v1beta".into();
        assert!(cache.load(&other).unwrap().is_none());
        std::env::remove_var(ENV);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn detail_does_not_resolve_unrelated_bundled_models() -> Result<()> {
        use crate::config::GenerationOptions;

        let cache =
            Cache::at(std::env::temp_dir().join(format!("aw-detail-{}", std::process::id())));
        let mut profile = crate::config::builtins().remove("gemini").unwrap();
        profile.api_key_env = None;
        let pro = "gemini-2.5-pro";
        profile.model = Some(pro.into());
        profile.options = Some(GenerationOptions::Gemini {
            thinking_budget: 128,
        });

        let contract = profile.validate_generation(pro, &[], &[])?;
        let detail = cache.detail(&profile, pro)?.expect("configured Pro");
        assert_eq!(detail.model.info.id, pro);
        assert_eq!(detail.model.local, contract);
        assert_eq!((detail.fetched_at, detail.fresh), (None, None));

        let sibling = "gemini-3.8-flash";
        assert!(profile.validate_generation(sibling, &[], &[]).is_err());
        assert!(cache.detail(&profile, sibling).is_err());
        assert!(cache.detail(&profile, "gemini-missing")?.is_none());
        Ok(())
    }

    #[cfg(feature = "http")]
    #[tokio::test]
    async fn first_run_candidates_are_discovered_not_bundled_reference_models() {
        let root = temp_dir("setup");
        let mut profile = crate::config::builtins().remove("anthropic").unwrap();
        profile.api_key_env = None;
        let cache = Cache::at(&root);
        let bundled = cache.view(&profile).unwrap();
        assert!(bundled
            .models
            .iter()
            .any(|m| m.info.origin == ModelOrigin::BundledReference));
        let discovered = ModelInfo {
            origin: ModelOrigin::ProviderDiscovery,
            ..ModelInfo::configured("claude-account-specific".into())
        };
        cache
            .store(&profile, vec![discovered], now().unwrap())
            .unwrap();
        let first_run = cache.for_setup(&profile).await.unwrap();
        assert_eq!(first_run, vec!["claude-account-specific"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(feature = "http")]
    #[tokio::test]
    async fn policy_reprojects_one_snapshot_and_manual_catalog_replaces_all_sources() {
        use crate::config::ModelPolicy;
        use crate::metering::{estimate, Breakdown, Gap};
        let root = temp_dir("scope");
        let cache = Cache::at(&root).for_connection("lab").unwrap();
        let mut profile =
            Profile::for_endpoint(ProviderKind::Anthropic, "https://api.anthropic.com/v1");
        profile.policy = ModelPolicy {
            discovery: Some(DiscoveryMode::Cached),
            include: Some(vec!["first".into()]),
            ..Default::default()
        };
        let observed = |id: &str| ModelInfo {
            origin: ModelOrigin::ProviderDiscovery,
            context_tokens: Some(4096),
            ..ModelInfo::configured(id.into())
        };
        let mut second = observed("second");
        second.facets.tariff = Some(ReportedTariff {
            per_unit: [
                (RateUnit::InputToken, ReportedRate::Usd("0.000001".into())),
                (RateUnit::OutputToken, ReportedRate::Usd("0.000002".into())),
            ]
            .into(),
            ..Default::default()
        });
        let models = vec![observed("first"), second.clone()];
        let saved = cache.store(&profile, models, now().unwrap()).unwrap();
        assert_eq!(saved.models, [observed("first")]);

        profile.policy.include = Some(vec!["second".into()]);
        profile.policy.defaults.capabilities.context_tokens = Some(8192);
        assert_eq!(cache.for_setup(&profile).await.unwrap(), ["second"]);
        assert!(cache.detail(&profile, "first").unwrap().is_none());
        let view = cache.view(&profile).unwrap();
        assert_eq!(view.models.len(), 1);
        assert_eq!(view.models[0].info, second);
        assert_eq!(view.models[0].projected.context_tokens, Some(8192));
        assert_eq!(view.models[0].policy_sources, [PolicySource::Provider]);

        let reported = view.models[0].pricing.clone().unwrap();
        assert_eq!(reported.origin, PriceOrigin::ProviderReported);
        cache
            .set_price(&profile, "second", reported.clone())
            .unwrap();

        profile.model = Some("configured".into());
        profile.policy = ModelPolicy {
            catalog: Some(vec!["second".into(), "hidden".into()]),
            exclude: vec!["hidden".into()],
            ..Default::default()
        };
        assert!(cache.load(&profile).unwrap().is_none());
        assert_eq!(cache.for_setup(&profile).await.unwrap(), ["second"]);
        let manual = cache.view(&profile).unwrap();
        assert_eq!(manual.models.len(), 1);
        assert_eq!(
            manual.models[0].info,
            ModelInfo::configured("second".into())
        );
        // Manual listing hides the observation, not an identical named price.
        let usage = Breakdown::from_disjoint_tokens(1, 2, 0, 0, 0, 0).unwrap();
        let expiry = saved.fetched_at + CACHE_TTL_SECS;
        let named = cache.quote(&profile, "second").unwrap().unwrap();
        assert_eq!(named.origin, PriceOrigin::ConnectionOverride);
        assert_eq!(named.observed_at, None);
        assert_eq!(
            manual.models[0].pricing.as_ref().unwrap().origin,
            named.origin
        );
        let price = |quote: &crate::metering::Quote, at| estimate(Some(quote), &usage, Some(at));
        assert_eq!(price(&named, expiry + 1).estimated_micro_usd(), Some(5));
        cache.remove_price(&profile, "second").unwrap();
        assert!(cache.quote(&profile, "second").unwrap().is_none());

        profile.policy.catalog = None;
        profile.policy.discovery = Some(DiscoveryMode::Cached);
        let restored = cache.detail(&profile, "second").unwrap().unwrap();
        assert_eq!(reported.estimate_micro_usd(1, 2), Some(5));
        assert_eq!(restored.model.pricing, Some(reported));
        let quote = cache.quote(&profile, "second").unwrap().unwrap();
        assert_eq!(quote.origin, PriceOrigin::ProviderReported);
        assert_eq!(quote.observed_at, Some(saved.fetched_at));
        assert_eq!(price(&quote, expiry).estimated_micro_usd(), Some(5));
        let stale = price(&quote, expiry + 1);
        assert_eq!(stale.gaps, [Gap::StaleQuote].into());
        assert_eq!(stale.estimated_micro_usd(), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn metered_attempt_keeps_its_original_rate_and_accepts_one_matching_late_charge() {
        use crate::metering::{Breakdown, Charge, CreditPolicy, Currency, Gap, Meter};
        let root = temp_dir("pin");
        let cache = Cache::at(&root).for_connection("lab").unwrap();
        let profile = crate::config::builtins().remove("llama").unwrap();
        let mut price = Pricing {
            input_micro_usd_per_mtok: 1_000_000,
            output_micro_usd_per_mtok: 2_000_000,
            cache_read_micro_usd_per_mtok: None,
            cache_write_micro_usd_per_mtok: None,
            origin: PriceOrigin::ConnectionOverride,
        };
        cache.set_price(&profile, "m", price.clone()).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let meter = Meter::new("lab", move |attempt| tx.send(attempt).unwrap())
            .unwrap()
            .with_rates(&cache, &profile, "m")
            .unwrap();
        let mut pending = meter.begin(&profile, "m", None, None);
        price.input_micro_usd_per_mtok = 0;
        cache.set_price(&profile, "m", price.clone()).unwrap();
        let usage = Breakdown::from_disjoint_tokens(1, 1, 0, 0, 0, 0).unwrap();
        pending.terminal(&usage.totals);
        drop(pending);
        let mut report = rx.try_recv().unwrap();
        assert_eq!(report.estimate().estimated_micro_usd(), Some(3));
        assert_eq!(
            report.quote.as_ref().unwrap().origin,
            PriceOrigin::ConnectionOverride
        );
        assert!(report.compare(CreditPolicy::UsdOnly).is_none());
        let late = Charge::parse(Currency::Usd, "0.000003000001").unwrap();
        report.record_charge(report.id, late).unwrap();
        assert_eq!(
            report
                .compare(CreditPolicy::UsdOnly)
                .unwrap()
                .reported_minus_estimated_pico_usd,
            1
        );
        assert!(report
            .record_charge(report.id, Charge::parse(Currency::Usd, "0").unwrap())
            .is_err());
        assert_eq!(report.observation.reported_charge, Some(late));

        // A reported substitution cannot select the cheaper card, even if pinned.
        cache.set_price(&profile, "other", price).unwrap();
        let meter = meter.with_rates(&cache, &profile, "other").unwrap();
        let mut pending = meter.begin(&profile, "m", None, None);
        pending
            .observation()
            .openai(&serde_json::json!({"model":"other"}), "", false);
        pending.terminal(&usage.totals);
        drop(pending);
        let mut routed = rx.try_recv().unwrap();
        routed.record_charge(routed.id, late).unwrap();
        let estimate = routed.estimate();
        assert_eq!(routed.quote.as_ref().unwrap().model, "m");
        assert_eq!(estimate.gaps, [Gap::DifferentModel].into());
        assert_eq!(estimate.subtotal_pico_usd, Some(3_000_000));
        assert_eq!(estimate.total_pico_usd(), None);
        assert!(routed.compare(CreditPolicy::UsdOnly).is_none());

        // A later detail must not erase reasoning that exceeded the completion total.
        let mut pending = meter.begin(&profile, "m", None, None);
        for frame in [
            serde_json::json!({"prompt_tokens":1,"completion_tokens":1,
                "completion_tokens_details":{"reasoning_tokens":2}}),
            serde_json::json!({"completion_tokens_details":{"reasoning_tokens":0}}),
        ] {
            pending
                .observation()
                .openai(&serde_json::json!({"usage":frame}), "", false);
        }
        pending.terminal(&usage.totals);
        drop(pending);
        let mut report = rx.try_recv().unwrap();
        let estimate = report.estimate();
        assert!(
            estimate.gaps.contains(&Gap::InconsistentCounters),
            "{estimate:?}"
        );
        assert_eq!(estimate.total_pico_usd(), None);
        report.record_charge(report.id, late).unwrap();
        assert_eq!(report.observation.reported_charge, Some(late));

        drop(meter.begin(&profile, "m", None, Some("different-key")));
        let unconfirmed = rx.try_recv().unwrap();
        assert!(
            unconfirmed.quote.is_none()
                && unconfirmed
                    .estimate()
                    .gaps
                    .contains(&Gap::UnconfirmedStream)
        );
        assert!(!serde_json::to_string(&unconfirmed)
            .unwrap()
            .contains("different-key"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn local_prices_are_precise_private_locked_and_destination_scoped() {
        use crate::metering::{Breakdown, Gap, Meter};
        let root = temp_dir("prices");
        let cache = Cache::at(&root);
        let p = crate::config::builtins().remove("ollama").unwrap();
        let price = Pricing {
            input_micro_usd_per_mtok: parse_usd_per_mtok("3.25").unwrap(),
            output_micro_usd_per_mtok: parse_usd_per_mtok("18").unwrap(),
            cache_read_micro_usd_per_mtok: Some(parse_usd_per_mtok("0.4").unwrap()),
            cache_write_micro_usd_per_mtok: None,
            origin: PriceOrigin::UserOverride,
        };
        let c1 = cache.clone();
        let c2 = cache.clone();
        let p1 = p.clone();
        let p2 = p.clone();
        let price1 = price.clone();
        let price2 = price.clone();
        let a = std::thread::spawn(move || c1.set_price(&p1, "alpha", price1).unwrap());
        let b = std::thread::spawn(move || c2.set_price(&p2, "beta", price2).unwrap());
        a.join().unwrap();
        b.join().unwrap();
        assert_eq!(cache.price(&p, "alpha").unwrap(), Some(price.clone()));
        assert_eq!(cache.price(&p, "beta").unwrap(), Some(price.clone()));
        let lab = cache.clone().for_connection("lab").unwrap();
        let home = cache.clone().for_connection("home").unwrap();
        let mut discount = price.clone();
        discount.input_micro_usd_per_mtok = 0;
        discount.cache_read_micro_usd_per_mtok = None;
        lab.set_price(&p, "alpha", discount.clone()).unwrap();
        discount.origin = PriceOrigin::ConnectionOverride;
        assert_eq!(lab.price(&p, "alpha").unwrap(), Some(discount));
        assert_eq!(home.price(&p, "alpha").unwrap(), Some(price.clone()));
        assert_eq!(cache.price(&p, "alpha").unwrap(), Some(price.clone()));

        // Pin by meter name, not by the supplied cache's name.
        let (tx, rx) = std::sync::mpsc::channel();
        let meters = [("lab", &home), ("home", &lab)].map(|(name, cache)| {
            let tx = tx.clone();
            Meter::new(name, move |attempt| tx.send(attempt).unwrap())
                .unwrap()
                .with_rates(cache, &p, "alpha")
                .unwrap()
        });
        lab.remove_price(&p, "alpha").unwrap();
        let usage = Breakdown::from_disjoint_tokens(1000, 1000, 1000, 0, 0, 0).unwrap();
        let [lab_report, home_report] = meters.map(|meter| {
            let mut pending = meter.begin(&p, "alpha", None, None);
            pending.observation().usage.cache_read = usage.cache_read;
            pending.terminal(&usage.totals);
            drop(pending);
            rx.try_recv().unwrap()
        });
        assert_eq!(lab_report.connection, "lab");
        let partial = lab_report.estimate();
        assert_eq!(partial.subtotal_pico_usd, Some(18_000_000_000));
        assert_eq!(
            partial.gaps,
            [Gap::MissingRate(RateUnit::CacheReadToken)].into()
        );
        assert_eq!(partial.total_pico_usd(), None);
        assert_eq!(
            lab_report.quote.unwrap().origin,
            PriceOrigin::ConnectionOverride
        );
        assert_eq!(home_report.connection, "home");
        assert_eq!(home_report.estimate().estimated_micro_usd(), Some(21_650));
        assert_eq!(home_report.quote.unwrap().origin, PriceOrigin::UserOverride);

        assert_eq!(lab.price(&p, "alpha").unwrap(), Some(price.clone()));
        assert_eq!(price.estimate_micro_usd(1000, 1000), Some(21_250));
        assert_eq!(
            price.estimate_with_cache_micro_usd(1000, 1000, 1000, 0),
            Some(21_650)
        );
        assert_eq!(price.estimate_with_cache_micro_usd(1000, 1000, 0, 10), None);
        let mut other = p.clone();
        other.base_url = "http://127.0.0.1:19000".into();
        assert!(cache.price(&other, "alpha").unwrap().is_none());
        cache.remove_price(&p, "alpha").unwrap();
        assert!(cache.price(&p, "alpha").unwrap().is_none());
        assert!(cache.price(&p, "beta").unwrap().is_some());
        assert_eq!(
            cache.view(&p).unwrap().models.len(),
            0,
            "a price override is not model availability authority"
        );
        let listing = std::fs::read_dir(&root)
            .unwrap()
            .collect::<std::io::Result<Vec<_>>>()
            .unwrap();
        assert!(!listing.is_empty());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for entry in listing {
                assert_eq!(entry.metadata().unwrap().permissions().mode() & 0o077, 0);
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn bundled_reference_is_descriptive_not_auto_selected_or_cross_host_available() {
        let mut p = crate::config::builtins().remove("anthropic").unwrap();
        let catalog = View::merge(&p, None, &BTreeMap::new(), 1, None).unwrap();
        assert!(catalog
            .models
            .iter()
            .any(|m| m.info.id == "claude-sonnet-5-5"
                && m.projected.context_tokens == Some(1_000_000)
                && m.info.origin == ModelOrigin::BundledReference
                && m.info.reference_as_of.as_deref() == Some("2026-10-09")
                && m.pricing.is_none()));
        assert_eq!(p.model, None, "reference catalog must not select a model");
        p.base_url = "https://custom-provider.example/v1".into();
        assert!(
            View::merge(&p, None, &BTreeMap::new(), 1, None)
                .unwrap()
                .models
                .is_empty(),
            "another host must never inherit official reference IDs"
        );
        let mut local = crate::config::builtins().remove("ollama").unwrap();
        local.model = Some("my-model".into());
        let catalog = View::merge(&local, None, &BTreeMap::new(), 1, None).unwrap();
        assert_eq!(catalog.models.len(), 1);
        assert_eq!(catalog.models[0].info.origin, ModelOrigin::Configured);
        assert_eq!(catalog.models[0].pricing, None);
    }

    #[test]
    fn decimal_price_is_exact_and_scoped() {
        assert_eq!(parse_usd_per_mtok("3.25").unwrap(), 3_250_000);
        assert_eq!(parse_usd_per_token("0.00000325").unwrap(), 3_250_000);
        for bad in [
            "-1",
            "+1",
            "1e-6",
            "NaN",
            "",
            "0.0000001",
            "1.2345678",
            " 2",
            "3.",
        ] {
            assert!(parse_usd_per_mtok(bad).is_err(), "{bad}");
        }
        let price = Pricing {
            input_micro_usd_per_mtok: 3_000_000,
            output_micro_usd_per_mtok: 15_000_000,
            cache_read_micro_usd_per_mtok: None,
            cache_write_micro_usd_per_mtok: None,
            origin: PriceOrigin::UserOverride,
        };
        assert_eq!(price.estimate_micro_usd(1000, 1000), Some(18_000));
        assert_eq!(price.estimate_with_cache_micro_usd(1000, 1000, 1, 0), None);
        assert_eq!(
            price.estimate_with_cache_micro_usd(1000, 1000, 0, 0),
            Some(18_000)
        );

        // Both lines fit; one more token overflows the sum before rounding.
        let rate = parse_usd_per_mtok("100000").unwrap();
        let maximum = Pricing {
            input_micro_usd_per_mtok: rate,
            output_micro_usd_per_mtok: rate,
            ..price
        };
        let input = 100_000_000;
        assert_eq!(
            maximum.estimate_micro_usd(input, 84_467_440),
            Some(18_446_744_000_000)
        );
        let output = 84_467_441;
        assert_eq!(maximum.estimate_micro_usd(input, output), None);
        let usage =
            crate::metering::Breakdown::from_disjoint_tokens(input, output, 0, 0, 0, 0).unwrap();
        let over = ReportedTariff::from(&maximum).estimate(&usage, None);
        assert_eq!(over.gaps, [crate::metering::Gap::Overflow].into());
        assert_eq!(
            over.lines[&RateUnit::InputToken].amount_pico_usd,
            Some(input * rate)
        );
        assert_eq!(
            over.lines[&RateUnit::OutputToken].amount_pico_usd,
            Some(output * rate)
        );
        assert_eq!(over.subtotal_pico_usd, None);
    }
}
