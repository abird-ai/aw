//! Personal connection credentials. Separate from Session, OAuth and shared
//! provider-account authority. Only the local application binds a vault reader.
use crate::{
    config::{self, FileConfig, Profile, StoredKey},
    Error, Result,
};
#[cfg(feature = "durable")]
use aw_store::{LocalSecretStore, SecretStore};
use std::path::Path;
use zeroize::Zeroizing;

/// A write-only draft. No Debug, Clone, serialization or access from Profile.
pub struct ApiKey {
    generation: StoredKey,
    value: Zeroizing<String>,
}

impl ApiKey {
    pub const MAX_LEN: usize = 8192;

    pub fn new(value: Zeroizing<String>) -> Result<Self> {
        if !cfg!(feature = "durable") {
            return Err(Error::Denied("use an environment variable in this build"));
        }
        if value.is_empty()
            || value.len() > Self::MAX_LEN
            || !value.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(Error::Config(
                "Enter a single API key without whitespace (up to 8192 bytes).".into(),
            ));
        }
        Ok(Self {
            generation: StoredKey::fresh()?,
            value,
        })
    }

    pub fn id(&self, name: &str) -> StoredKey {
        let mut id = self.generation.clone();
        id.bind(name, read_key);
        id
    }

    /// Explicit preview before saving. No vault write or cache publication.
    pub async fn models(&self, profile: &Profile) -> Result<Vec<String>> {
        if profile.api_key_id.as_ref() != Some(&self.generation) {
            return Err(Error::Denied("connection changed; re-enter the API key"));
        }
        Ok(
            crate::discovery::fetch_catalog(profile, self.value.as_bytes())
                .await?
                .into_iter()
                .map(|m| m.id)
                .collect(),
        )
    }
}

pub fn load(path: Option<&Path>) -> Result<FileConfig> {
    let mut config = config::load(path)?;
    bind(&mut config);
    Ok(config)
}

pub(crate) fn bind(config: &mut FileConfig) {
    for (name, profile) in &mut config.profiles {
        if let Some(id) = &mut profile.api_key_id {
            id.bind(name, read_key);
        }
    }
}

// Connection settings outlive individual --state-dir choices. Use the existing
// encrypted backend, outside any SessionStore backup/restore inventory.
#[cfg(feature = "durable")]
fn vault(create: bool) -> Result<LocalSecretStore> {
    use std::path::PathBuf;
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/state")))
        .filter(|p| p.is_absolute())
        .ok_or_else(|| {
            Error::Config("set an absolute XDG_STATE_HOME or HOME for connection keys".into())
        })?;
    let root = base.join("abird/aw/connections");
    if create {
        aw_platform::ensure_private_dir(&root)?;
        LocalSecretStore::open(&root)
    } else {
        LocalSecretStore::open_existing(&root)
    }
}

#[cfg(feature = "durable")]
fn reference(name: &str, profile: &Profile) -> Result<String> {
    // The fingerprint covers the random generation, API, exact URL and CA.
    aw_store::provider_secret_ref(&config::destination_fingerprint(profile)?, name, 1)
}

#[cfg(feature = "durable")]
fn read_key(name: &str, profile: &Profile) -> Result<Zeroizing<String>> {
    let bytes = vault(false)
        .and_then(|v| v.get(&reference(name, profile)?))
        .map_err(|_| {
            Error::Config("stored API key unavailable; replace it in Connections".into())
        })?;
    let value = std::str::from_utf8(&bytes).map_err(|_| Error::Denied("invalid stored API key"))?;
    Ok(Zeroizing::new(value.to_owned()))
}

#[cfg(not(feature = "durable"))]
fn read_key(_: &str, _: &Profile) -> Result<Zeroizing<String>> {
    Err(Error::Denied("stored API keys require the full build"))
}

pub fn available(name: &str, profile: &Profile) -> bool {
    #[cfg(feature = "durable")]
    if profile.api_key_id.is_some() {
        return vault(false)
            .and_then(|v| v.exists(&reference(name, profile)?))
            .unwrap_or(false);
    }
    let _ = name;
    profile
        .api_key_env
        .as_ref()
        .is_some_and(|key| std::env::var_os(key).is_some_and(|v| !v.is_empty()))
}

/// Stage a fresh immutable generation, publish through the usual config CAS,
/// then retire only the generation this edit actually replaced or removed.
#[cfg(feature = "durable")]
pub fn save_changes(
    path: Option<&Path>,
    before: &FileConfig,
    after: &FileConfig,
    key: Option<&ApiKey>,
) -> Result<FileConfig> {
    let mut staged = None;
    if let Some(key) = key {
        let (name, profile) = after
            .profiles
            .iter()
            .find(|(_, p)| p.api_key_id.as_ref() == Some(&key.generation))
            .ok_or(Error::Denied("missing connection for new API key"))?;
        profile.validate()?;
        let store = vault(true)?;
        let id = reference(name, profile)?;
        store.put(&id, key.value.as_bytes())?;
        staged = Some((store, id));
    }
    let mut committed = match config::save_changes(path, before, after) {
        Ok(cfg) => cfg,
        Err(error) => {
            // A late fsync error can mean the rename already succeeded. Never
            // erase a possibly published generation on an ambiguous failure.
            if let Some((store, id)) = staged {
                if matches!(
                    error,
                    Error::Conflict(_) | Error::Limit(_) | Error::Config(_)
                ) {
                    store.delete(&id)?;
                }
            }
            return Err(error);
        }
    };
    bind(&mut committed);
    for (name, old) in &before.profiles {
        if old.api_key_id.is_none()
            || old.api_key_id.as_ref()
                == after.profiles.get(name).and_then(|p| p.api_key_id.as_ref())
        {
            continue;
        }
        if vault(false)
            .and_then(|v| v.delete(&reference(name, old)?))
            .is_err()
        {
            eprintln!("Connection saved, but the previous local key could not be removed from SecretStore.");
        }
    }
    Ok(committed)
}

#[cfg(not(feature = "durable"))]
pub fn save_changes(
    path: Option<&Path>,
    before: &FileConfig,
    after: &FileConfig,
    _: Option<&ApiKey>,
) -> Result<FileConfig> {
    if before
        .profiles
        .iter()
        .any(|(name, old)| old.api_key_id.is_some() && after.profiles.get(name) != Some(old))
    {
        return Err(Error::Denied("manage stored API keys in the full build"));
    }
    config::save_changes(path, before, after)
}
