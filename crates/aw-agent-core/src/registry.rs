//! Private staged definition-registry publication primitive.
//!
//! A leaf builds and validates one complete successor against an immutable base,
//! then CAS-publishes that already-built snapshot. The first consumer is
//! EventTypeRegistry; later leaf registries reuse this exact owner.

use crate::{publication, DriverKey, Error, Result};
use std::{
    any::Any,
    collections::BTreeMap,
    marker::PhantomData,
    sync::{Arc, Mutex},
};

/// Shared native implementation custody for typed definition leaves.
/// Type erasure is confined to registration/lookup; callers get Arc<T>.
#[derive(Clone)]
pub(crate) struct NativeDefinition(Arc<Mutex<Arc<dyn Any + Send + Sync>>>);

impl NativeDefinition {
    pub(crate) fn new<T: Send + Sync + 'static>(value: T) -> Self {
        Self::from_arc(Arc::new(value))
    }

    /// Preserve a native owner's existing allocation and its Arc/Weak custody.
    pub(crate) fn from_arc<T: Send + Sync + 'static>(value: Arc<T>) -> Self {
        Self(Arc::new(Mutex::new(value)))
    }

    pub(crate) fn get<T: Send + Sync + 'static>(&self) -> Result<Arc<T>> {
        self.0
            .lock()
            .map_err(|_| Error::Storage("native definition poisoned"))?
            .clone()
            .downcast::<T>()
            .map_err(|_| Error::Denied("native definition implementation type changed"))
    }

    /// Immutable published snapshots share a single implementation owner.
    /// Exact Arc uniqueness also excludes outstanding Weak references,
    /// which could otherwise resurrect a user during retirement. No lock
    /// is held during the actual driver/provider invocation.
    pub(crate) fn require_idle(&self) -> Result<()> {
        let mut implementation = self
            .0
            .lock()
            .map_err(|_| Error::Storage("native definition poisoned"))?;
        if Arc::get_mut(&mut *implementation).is_none() {
            return Err(Error::Conflict("native definition still has live users"));
        }
        Ok(())
    }
}

/// Owner-issued implementation and contract identity, independent of publication revisions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentVersion {
    implementation_revision: String,
    contract_version: u32,
}

impl ComponentVersion {
    pub fn new(implementation_revision: impl Into<String>, contract_version: u32) -> Result<Self> {
        let implementation_revision = implementation_revision.into();
        validate_implementation_revision(&implementation_revision)?;
        if contract_version == 0 {
            return Err(Error::Config(
                "component contract version must be positive".into(),
            ));
        }
        Ok(Self {
            implementation_revision,
            contract_version,
        })
    }

    pub fn implementation_revision(&self) -> &str {
        &self.implementation_revision
    }

    pub const fn contract_version(&self) -> u32 {
        self.contract_version
    }
}

/// Driver registrations use the same exact component version.
pub type DriverVersion = ComponentVersion;

/// Events, handlers and Views use their schema as their component interface.
/// A bare schema supports ordinary leaf operations; checked harness preparation
/// requires a pinned implementation. Neither form changes the wire descriptor.
#[derive(Clone, Debug)]
pub enum SchemaRegistration {
    SchemaOnly(u32),
    Pinned(ComponentVersion),
}

impl From<u32> for SchemaRegistration {
    fn from(schema: u32) -> Self {
        Self::SchemaOnly(schema)
    }
}

impl From<ComponentVersion> for SchemaRegistration {
    fn from(version: ComponentVersion) -> Self {
        Self::Pinned(version)
    }
}

impl SchemaRegistration {
    pub(crate) fn schema_version(&self) -> u32 {
        match self {
            Self::SchemaOnly(schema) => *schema,
            Self::Pinned(version) => version.contract_version(),
        }
    }

    pub(crate) fn component_version(&self) -> Option<&ComponentVersion> {
        match self {
            Self::SchemaOnly(_) => None,
            Self::Pinned(version) => Some(version),
        }
    }
}

/// A bare key leaves the new registration unversioned; `(key, version)` pins it.
#[derive(Clone, Debug)]
pub struct DriverRegistration<K> {
    pub key: K,
    pub component_version: Option<DriverVersion>,
}

impl<K> From<K> for DriverRegistration<K> {
    fn from(key: K) -> Self {
        Self {
            key,
            component_version: None,
        }
    }
}

impl<K> From<(K, DriverVersion)> for DriverRegistration<K> {
    fn from((key, version): (K, DriverVersion)) -> Self {
        Self {
            key,
            component_version: Some(version),
        }
    }
}

impl<'a> From<&'a String> for DriverRegistration<&'a str> {
    fn from(id: &'a String) -> Self {
        id.as_str().into()
    }
}

impl<'a> From<(&'a String, DriverVersion)> for DriverRegistration<&'a str> {
    fn from((id, version): (&'a String, DriverVersion)) -> Self {
        (id.as_str(), version).into()
    }
}

/// Proof of one insertion, not just its assigned name/revision (which a retry can reuse).
/// Handles do not pin the implementation or publisher.
#[derive(Debug)]
pub(crate) struct DriverHandle<D, T> {
    pub(crate) descriptor: D,
    registration: Arc<Option<DriverVersion>>,
    implementation: PhantomData<fn() -> T>,
}

impl<D, T> DriverHandle<D, T> {
    pub(crate) fn component_version(&self) -> Option<&DriverVersion> {
        self.registration.as_ref().as_ref()
    }
}

impl<D: Clone, T> Clone for DriverHandle<D, T> {
    fn clone(&self) -> Self {
        Self {
            descriptor: self.descriptor.clone(),
            registration: self.registration.clone(),
            implementation: PhantomData,
        }
    }
}

impl<D: PartialEq, T> PartialEq for DriverHandle<D, T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.registration, &other.registration) && self.descriptor == other.descriptor
    }
}

impl<D: Eq, T> Eq for DriverHandle<D, T> {}

#[derive(Clone)]
struct DriverEntry<D, V> {
    descriptor: D,
    validation: V,
    registration: Arc<Option<DriverVersion>>,
    implementation: NativeDefinition,
}

impl<D: Clone, V> DriverEntry<D, V> {
    fn handle<T>(&self) -> DriverHandle<D, T> {
        DriverHandle {
            descriptor: self.descriptor.clone(),
            registration: self.registration.clone(),
            implementation: PhantomData,
        }
    }
}

/// Storage shared by the DriverKey-based native leaves, not their maintenance policy.
#[derive(Clone)]
pub(crate) struct DriverDefinitions<D, V = ()> {
    pub(crate) revision: u64,
    // Unrelated root publications retain the same immutable leaf map.
    entries: Arc<BTreeMap<DriverKey, DriverEntry<D, V>>>,
}

impl<D, V> Default for DriverDefinitions<D, V> {
    fn default() -> Self {
        Self {
            revision: 0,
            entries: Arc::default(),
        }
    }
}

impl<D: Clone + Eq, V: Clone> DriverDefinitions<D, V> {
    pub(crate) fn require_revision(&self, expected: Option<u64>) -> Result<()> {
        if expected.is_some_and(|revision| revision != self.revision) {
            return Err(Error::Conflict("stale registry revision"));
        }
        Ok(())
    }

    fn next_revision(&self) -> Result<u64> {
        self.revision
            .checked_add(1)
            .ok_or(Error::Limit("registry revision exhausted"))
    }

    fn check_count(count: usize) -> Result<()> {
        if count > 1024 {
            return Err(Error::Limit("too many registered driver definitions"));
        }
        Ok(())
    }

    pub(crate) fn validate(&self) -> Result<()> {
        Self::check_count(self.entries.len())
    }

    pub(crate) fn register<T: Send + Sync + 'static>(
        &mut self,
        registration: DriverRegistration<DriverKey>,
        implementation: T,
        describe: impl FnOnce(&DriverKey, u64) -> (D, V),
    ) -> Result<DriverHandle<D, T>> {
        registration.key.validate()?;
        if self.entries.contains_key(&registration.key) {
            return Err(Error::Conflict("driver definition is already registered"));
        }
        Self::check_count(self.entries.len() + 1)?;
        let revision = self.next_revision()?;
        Ok(self.install(registration, implementation, revision, describe))
    }

    fn install<T: Send + Sync + 'static>(
        &mut self,
        registration: DriverRegistration<DriverKey>,
        implementation: T,
        revision: u64,
        describe: impl FnOnce(&DriverKey, u64) -> (D, V),
    ) -> DriverHandle<D, T> {
        let (descriptor, validation) = describe(&registration.key, revision);
        let entry = DriverEntry {
            descriptor,
            validation,
            registration: Arc::new(registration.component_version),
            implementation: NativeDefinition::new(implementation),
        };
        let handle = entry.handle();
        Arc::make_mut(&mut self.entries).insert(registration.key, entry);
        self.revision = revision;
        handle
    }

    pub(crate) fn handle<T: Send + Sync + 'static>(
        &self,
        key: &DriverKey,
    ) -> Result<DriverHandle<D, T>> {
        key.validate()?;
        let entry = self
            .entries
            .get(key)
            .ok_or(Error::Denied("driver registration unavailable"))?;
        drop(entry.implementation.get::<T>()?);
        Ok(entry.handle())
    }

    /// Caller owns the exclusive publisher. Validation may not retain an implementation user.
    pub(crate) fn replace_validated<T: Send + Sync + 'static, U: Send + Sync + 'static>(
        &mut self,
        key: &DriverKey,
        handle: &DriverHandle<D, T>,
        component_version: Option<DriverVersion>,
        implementation: U,
        describe: impl FnOnce(&DriverKey, u64) -> (D, V),
        validate: impl FnOnce(&T, &U) -> Result<()>,
    ) -> Result<DriverHandle<D, U>> {
        let previous = self.exact(key, handle)?;
        let revision = self.next_revision()?;
        previous.require_idle()?;
        {
            let user = previous.get::<T>()?;
            validate(&user, &implementation)?;
        }
        previous.require_idle()?;
        Ok(self.install(
            DriverRegistration {
                key: key.clone(),
                component_version,
            },
            implementation,
            revision,
            describe,
        ))
    }

    pub(crate) fn exact<T>(
        &self,
        key: &DriverKey,
        handle: &DriverHandle<D, T>,
    ) -> Result<&NativeDefinition> {
        self.entries
            .get(key)
            .filter(|entry| {
                entry.descriptor == handle.descriptor
                    && Arc::ptr_eq(&entry.registration, &handle.registration)
            })
            .map(|entry| &entry.implementation)
            .ok_or(Error::Denied("driver registration unavailable"))
    }

    pub(crate) fn definition(&self, key: &DriverKey) -> Option<(&D, &NativeDefinition, &V)> {
        self.entries
            .get(key)
            .map(|entry| (&entry.descriptor, &entry.implementation, &entry.validation))
    }

    pub(crate) fn descriptor(&self, key: &DriverKey) -> Option<&D> {
        self.entries.get(key).map(|entry| &entry.descriptor)
    }

    pub(crate) fn list(&self) -> Vec<D> {
        self.entries
            .values()
            .map(|entry| entry.descriptor.clone())
            .collect()
    }

    /// Caller owns the exclusive publisher and any family-specific maintenance checks.
    pub(crate) fn remove_idle<T: Send + Sync + 'static>(
        &mut self,
        key: &DriverKey,
        handle: &DriverHandle<D, T>,
    ) -> Result<u64> {
        let implementation = self.exact(key, handle)?;
        drop(implementation.get::<T>()?);
        implementation.require_idle()?;
        let revision = self.next_revision()?;
        Arc::make_mut(&mut self.entries).remove(key);
        self.revision = revision;
        Ok(revision)
    }
}

pub(crate) const MAX_IMPLEMENTATION_REVISION_BYTES: usize = 256;

pub(crate) fn validate_token(value: &str, max_bytes: usize) -> Result<()> {
    if value.is_empty()
        || value.len() > max_bytes
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-:".contains(&b))
    {
        return Err(Error::Config(
            "native declaration requires a bounded nonempty ASCII identifier".into(),
        ));
    }
    Ok(())
}

pub(crate) fn validate_implementation_revision(value: &str) -> Result<()> {
    validate_token(value, MAX_IMPLEMENTATION_REVISION_BYTES)
}

pub(crate) const MAX_REGISTRATION_COMPONENT_BYTES: usize = 48;

/// Check a native registration namespace without staging any definitions.
pub fn validate_extension_id(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > MAX_REGISTRATION_COMPONENT_BYTES
        || !value.is_ascii()
        || !value
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase())
        || !value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-' | b'.')
        })
    {
        return Err(Error::Config(
            "ExtensionId requires a lowercase bounded slug".into(),
        ));
    }
    Ok(())
}

/// Check an extension-local registration ID, not a qualified protocol name.
pub fn validate_local_id(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > MAX_REGISTRATION_COMPONENT_BYTES
        || !value.is_ascii()
        || !value
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase())
        || !value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
    {
        return Err(Error::Config(
            "local registration ID requires a lowercase bounded slug".into(),
        ));
    }
    Ok(())
}

pub(crate) struct StagedRegistry<T> {
    publisher: Arc<publication::Publisher<T>>,
    readers: publication::ReaderFactory<T>,
}

impl<T> Drop for StagedRegistry<T> {
    fn drop(&mut self) {
        // A brief upgraded commit fence must not keep the logical owner open.
        self.publisher.close();
    }
}

pub(crate) struct RegistryStage<T, R> {
    base: Arc<publication::Version<T>>,
    next: T,
    result: R,
}

impl<T> StagedRegistry<T>
where
    T: Send + Sync + 'static,
{
    pub(crate) fn new(initial: T) -> Self {
        let (publisher, readers) = publication::channel(initial);
        Self {
            publisher: Arc::new(publisher),
            readers,
        }
    }

    /// Borrow the live commit fence without pinning this registry for exclusive maintenance.
    pub(crate) fn commit_fence(&self) -> std::sync::Weak<publication::Publisher<T>> {
        Arc::downgrade(&self.publisher)
    }

    pub(crate) fn current(&self) -> Result<Arc<publication::Version<T>>> {
        self.publisher.current()
    }

    /// Nonblocking commit fence for a caller already holding another owner.
    pub(crate) fn try_with_latest<R>(&self, commit: impl FnOnce(&T) -> Result<R>) -> Result<R> {
        self.publisher
            .try_with_latest(|version| commit(&version.value))
    }

    pub(crate) fn stage<R>(
        &self,
        expected_revision: Option<u64>,
        build: impl FnOnce(&T, u64) -> Result<(T, R)>,
        validate: impl FnOnce(&T) -> Result<()>,
    ) -> Result<RegistryStage<T, R>> {
        let current = self.publisher.current()?;
        if expected_revision.is_some_and(|expected| expected != current.generation) {
            return Err(Error::Conflict("stale registry revision"));
        }
        let next_revision = current
            .generation
            .checked_add(1)
            .ok_or(Error::Limit("registry revision exhausted"))?;
        let (next, result) = build(&current.value, next_revision)?;
        validate(&next)?;
        Ok(RegistryStage {
            base: current,
            next,
            result,
        })
    }

    pub(crate) fn publish<R>(&self, stage: RegistryStage<T, R>) -> Result<(u64, R)> {
        self.publish_checked(stage, || Ok(()))
    }

    pub(crate) fn publish_checked<R>(
        &self,
        stage: RegistryStage<T, R>,
        check: impl FnOnce() -> Result<()>,
    ) -> Result<(u64, R)> {
        self.publish_stage(stage, false, check)
    }

    /// Do not count the inactive publication slot as live native custody.
    pub(crate) fn exclusive(owner: &mut Arc<Self>) -> Result<&mut Self> {
        let owner =
            Arc::get_mut(owner).ok_or(Error::Conflict("registry still has owners or readers"))?;
        owner.publisher.reclaim_inactive()?;
        Ok(owner)
    }

    /// Release the publisher's old definition custody after an exclusive withdrawal.
    pub(crate) fn withdraw<R>(&mut self, stage: RegistryStage<T, R>) -> Result<(u64, R)> {
        self.withdraw_checked(stage, || Ok(()))
    }

    pub(crate) fn withdraw_checked<R>(
        &mut self,
        stage: RegistryStage<T, R>,
        check: impl FnOnce() -> Result<()>,
    ) -> Result<(u64, R)> {
        self.publish_stage(stage, true, check)
    }

    fn publish_stage<R>(
        &self,
        stage: RegistryStage<T, R>,
        reclaim_stale: bool,
        check: impl FnOnce() -> Result<()>,
    ) -> Result<(u64, R)> {
        let RegistryStage { base, next, result } = stage;
        // On refusal, drop staged native definitions after unlocking the writer.
        let mut candidate = Some((next, result));
        self.publisher.update_if(Some(&base), reclaim_stale, |_| {
            check()?;
            Ok(candidate.take().expect("single staged publication"))
        })
    }

    pub(crate) fn reader_factory(&self) -> publication::ReaderFactory<T> {
        self.readers.clone()
    }
}
