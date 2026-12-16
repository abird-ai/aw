//! Vault definitions, not credentials or grants. The original staged
//! registry owns publication; typed native handles retain its exact identity.
use crate::{
    extension_registry::{DefinitionSnapshot, ExtensionRegistry},
    publication,
    registry::{DriverDefinitions, DriverHandle, StagedRegistry},
    DriverKey, DriverRegistration, DriverVersion, Error, Result,
};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Weak};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultProjection {
    Broker,
    Socket,
    File,
    Env,
}

/// Opaque provider-owned entry identity, never a credential or target path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VaultEntryRef {
    pub provider: DriverKey,
    pub entry: String,
}

impl VaultEntryRef {
    pub fn validate(&self) -> Result<()> {
        self.provider.validate()?;
        if self.entry.is_empty()
            || self.entry.len() > 512
            || !self
                .entry
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
        {
            return Err(Error::Config("invalid opaque Vault entry identity".into()));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultProviderDescriptor {
    pub provider: DriverKey,
    pub registration_revision: u64,
    pub projections: Vec<VaultProjection>,
}

pub struct VaultProviderHandle<T>(DriverHandle<VaultProviderDescriptor, T>);

impl<T> Clone for VaultProviderHandle<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> VaultProviderHandle<T> {
    pub fn component_version(&self) -> Option<&DriverVersion> {
        self.0.component_version()
    }

    pub fn descriptor(&self) -> &VaultProviderDescriptor {
        &self.0.descriptor
    }
}

pub(crate) type VaultProviderSnapshot = DriverDefinitions<VaultProviderDescriptor>;

pub(crate) fn register_in<T: Send + Sync + 'static>(
    snapshot: &mut VaultProviderSnapshot,
    provider: DriverRegistration<DriverKey>,
    mut projections: Vec<VaultProjection>,
    implementation: T,
) -> Result<VaultProviderHandle<T>> {
    projections.sort_unstable();
    projections.dedup();
    if projections.is_empty() {
        return Err(Error::Config(
            "VaultProvider needs a projection kind".into(),
        ));
    }
    snapshot
        .register(provider, implementation, |provider, revision| {
            (
                VaultProviderDescriptor {
                    provider: provider.clone(),
                    projections,
                    registration_revision: revision,
                },
                (),
            )
        })
        .map(VaultProviderHandle)
}

pub(crate) fn get_in<T: Send + Sync + 'static>(
    snapshot: &VaultProviderSnapshot,
    handle: &VaultProviderHandle<T>,
) -> Result<Arc<T>> {
    snapshot
        .exact(&handle.descriptor().provider, &handle.0)?
        .get()
}

/// The caller holds exclusive publication custody for the whole root.
pub(crate) fn remove_in<T: Send + Sync + 'static>(
    snapshot: &mut VaultProviderSnapshot,
    handle: &VaultProviderHandle<T>,
) -> Result<u64> {
    snapshot.remove_idle(&handle.descriptor().provider, &handle.0)
}

#[derive(Clone)]
pub struct VaultProviderRegistry {
    owner: Arc<StagedRegistry<DefinitionSnapshot>>,
}

pub struct VaultProviderRegistryReader {
    reader: publication::Reader<DefinitionSnapshot>,
    _owner: Weak<StagedRegistry<DefinitionSnapshot>>,
}

impl Default for VaultProviderRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl VaultProviderRegistry {
    pub fn new() -> Self {
        ExtensionRegistry::new().vault_providers()
    }

    pub(crate) fn from_owner(owner: Arc<StagedRegistry<DefinitionSnapshot>>) -> Self {
        Self { owner }
    }

    pub fn revision(&self) -> Result<u64> {
        Ok(self.owner.current()?.value.vault_providers.revision)
    }

    pub fn reader(&self) -> Result<VaultProviderRegistryReader> {
        Ok(VaultProviderRegistryReader {
            reader: self.owner.reader_factory().reader()?,
            _owner: Arc::downgrade(&self.owner),
        })
    }

    pub fn register<T: Send + Sync + 'static>(
        &self,
        provider: impl Into<DriverRegistration<DriverKey>>,
        projections: Vec<VaultProjection>,
        implementation: T,
    ) -> Result<VaultProviderHandle<T>> {
        self.register_if(provider, projections, implementation, None)
    }

    pub fn register_if<T: Send + Sync + 'static>(
        &self,
        provider: impl Into<DriverRegistration<DriverKey>>,
        projections: Vec<VaultProjection>,
        implementation: T,
        expected_revision: Option<u64>,
    ) -> Result<VaultProviderHandle<T>> {
        let stage = self.owner.stage(
            None,
            |current, _| {
                current
                    .vault_providers
                    .require_revision(expected_revision)?;
                let mut next = current.clone();
                let handle = register_in(
                    &mut next.vault_providers,
                    provider.into(),
                    projections,
                    implementation,
                )?;
                Ok((next, handle))
            },
            |next| next.vault_providers.validate(),
        )?;
        self.owner.publish(stage).map(|(_, handle)| handle)
    }

    /// Quiescent definition withdrawal only. No grant, provider entry or
    /// SecretStore mutation. Old handles fail closed; current durable
    /// grants may be unavailable until the original provider returns.
    pub fn remove<T: Send + Sync + 'static>(
        &mut self,
        handle: &VaultProviderHandle<T>,
        expected_revision: Option<u64>,
    ) -> Result<u64> {
        let owner = Arc::get_mut(&mut self.owner).ok_or(Error::Conflict(
            "VaultProvider registry has live owners or readers",
        ))?;
        let stage = owner.stage(
            None,
            |current, _| {
                current
                    .vault_providers
                    .require_revision(expected_revision)?;
                let mut next = current.clone();
                let revision = remove_in(&mut next.vault_providers, handle)?;
                Ok((next, revision))
            },
            |next| next.vault_providers.validate(),
        )?;
        owner.withdraw(stage).map(|(_, revision)| revision)
    }
}

impl VaultProviderRegistryReader {
    pub fn revision(&self) -> Result<u64> {
        Ok(self.reader.snapshot()?.value.vault_providers.revision)
    }

    pub fn get<T: Send + Sync + 'static>(&self, handle: &VaultProviderHandle<T>) -> Result<Arc<T>> {
        get_in(&self.reader.snapshot()?.value.vault_providers, handle)
    }

    pub fn require_projection(
        &self,
        entry: &VaultEntryRef,
        projection: VaultProjection,
    ) -> Result<()> {
        entry.validate()?;
        let snapshot = self.reader.snapshot()?;
        if snapshot
            .value
            .vault_providers
            .descriptor(&entry.provider)
            .is_none_or(|descriptor| !descriptor.projections.contains(&projection))
        {
            return Err(Error::Denied("VaultProvider projection unavailable"));
        }
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<VaultProviderDescriptor>> {
        Ok(self.reader.snapshot()?.value.vault_providers.list())
    }
}
