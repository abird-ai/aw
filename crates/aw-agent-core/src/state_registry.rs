//! Checked native State declarations, not mutable values or access grants.
//!
//! Application-owned handles and durable Agent keys share the original registry.
//! Their respective owners implement binding, authorization and value storage.

use crate::{
    extension_registry::{DefinitionSnapshot, ExtensionRegistry},
    publication,
    registry::{self, NativeDefinition, StagedRegistry},
    Error, Result,
};
use std::{collections::BTreeMap, fmt, marker::PhantomData, sync::Arc};

const MAX_STATE_DEFINITIONS: usize = 1024;
const MAX_STATE_LABEL_BYTES: usize = 128;

/// Intended allocation/sharing dimension, not proof of instance isolation or
/// compatible mutable writers. The original owner must bind actual instances.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateScope {
    Agent,
    Run,
    Revision,
    SharedService(String),
}

/// Immutable owner-attested state meaning, distinct from registration and code.
/// Equal declarations do not grant access or prove safe concurrent sharing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateContract {
    pub owner: String,
    pub namespace: String,
    pub key: String,
    pub scope: StateScope,
    pub schema_version: u32,
    pub semantic_contract: String,
}

impl StateContract {
    /// Validate declaration syntax only; no owner method or authority is invoked.
    pub fn validate(&self) -> Result<()> {
        for value in [&self.owner, &self.namespace, &self.key] {
            registry::validate_token(value, MAX_STATE_LABEL_BYTES)?;
        }
        if let StateScope::SharedService(service) = &self.scope {
            registry::validate_token(service, MAX_STATE_LABEL_BYTES)?;
        }
        registry::validate_token(
            &self.semantic_contract,
            registry::MAX_IMPLEMENTATION_REVISION_BYTES,
        )?;
        if self.schema_version == 0 {
            return Err(Error::Config(
                "State schema version must be positive".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateDescriptor {
    pub extension: String,
    pub id: String,
    pub implementation_revision: String,
    /// Native binding interface version, independent of the stored state schema.
    pub contract_version: u32,
    pub contract: StateContract,
    pub registration_revision: u64,
}

/// Exact native owner-handle registration. `T` is the original application
/// owner/service handle, not a mutable value snapshot. Possession grants nothing.
pub struct NativeStateKey<T: Send + Sync + 'static> {
    descriptor: StateDescriptor,
    registration: Arc<()>,
    implementation: PhantomData<fn() -> T>,
}

impl<T: Send + Sync + 'static> Clone for NativeStateKey<T> {
    fn clone(&self) -> Self {
        Self {
            descriptor: self.descriptor.clone(),
            registration: self.registration.clone(),
            implementation: PhantomData,
        }
    }
}

impl<T: Send + Sync + 'static> fmt::Debug for NativeStateKey<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NativeStateKey")
            .field("descriptor", &self.descriptor)
            .finish_non_exhaustive()
    }
}

impl<T: Send + Sync + 'static> PartialEq for NativeStateKey<T> {
    fn eq(&self, other: &Self) -> bool {
        self.descriptor == other.descriptor && Arc::ptr_eq(&self.registration, &other.registration)
    }
}
impl<T: Send + Sync + 'static> Eq for NativeStateKey<T> {}

impl<T: Send + Sync + 'static> NativeStateKey<T> {
    pub fn descriptor(&self) -> &StateDescriptor {
        &self.descriptor
    }

    pub fn contract(&self) -> &StateContract {
        &self.descriptor.contract
    }

    pub fn extension(&self) -> &str {
        &self.descriptor.extension
    }

    pub fn id(&self) -> &str {
        &self.descriptor.id
    }

    pub fn implementation_revision(&self) -> &str {
        &self.descriptor.implementation_revision
    }

    pub const fn contract_version(&self) -> u32 {
        self.descriptor.contract_version
    }

    pub const fn registration_revision(&self) -> u64 {
        self.descriptor.registration_revision
    }
}

/// Value-typed declaration for Store-owned Agent State. The key is not a grant.
pub struct StateKey<T: Send + Sync + 'static>(pub(crate) NativeStateKey<DurableState<T>>);

pub(crate) struct DurableState<T>(PhantomData<fn() -> T>);

impl<T: Send + Sync + 'static> Clone for StateKey<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: Send + Sync + 'static> StateKey<T> {
    pub fn descriptor(&self) -> &StateDescriptor {
        self.0.descriptor()
    }
}

pub(crate) fn register_durable_in<T: Send + Sync + 'static>(
    snapshot: &mut StateDefinitionSnapshot,
    extension: &str,
    id: &str,
    implementation_revision: &str,
    schema_version: u32,
    semantic_contract: &str,
) -> Result<StateKey<T>> {
    register_in(
        snapshot,
        extension,
        id,
        implementation_revision,
        1,
        StateContract {
            owner: extension.into(),
            namespace: "durable-agent".into(),
            key: id.into(),
            scope: StateScope::Agent,
            schema_version,
            semantic_contract: semantic_contract.into(),
        },
        Arc::new(DurableState(PhantomData)),
    )
    .map(StateKey)
}

#[derive(Clone)]
struct StateEntry {
    descriptor: StateDescriptor,
    registration: Arc<()>,
    implementation: NativeDefinition,
}

#[derive(Clone, Default)]
pub(crate) struct StateDefinitionSnapshot {
    pub(crate) revision: u64,
    entries: BTreeMap<(String, String, String), StateEntry>,
}

fn entry_key(descriptor: &StateDescriptor) -> (String, String, String) {
    (
        descriptor.extension.clone(),
        descriptor.id.clone(),
        descriptor.implementation_revision.clone(),
    )
}

fn require_revision(snapshot: &StateDefinitionSnapshot, expected: Option<u64>) -> Result<()> {
    if expected.is_some_and(|revision| revision != snapshot.revision) {
        return Err(Error::Conflict("stale State registry revision"));
    }
    Ok(())
}

fn next_revision(snapshot: &StateDefinitionSnapshot) -> Result<u64> {
    snapshot
        .revision
        .checked_add(1)
        .ok_or(Error::Limit("State registry revision exhausted"))
}

pub(crate) fn validate_snapshot(snapshot: &StateDefinitionSnapshot) -> Result<()> {
    if snapshot.entries.len() > MAX_STATE_DEFINITIONS {
        return Err(Error::Limit("too many registered State definitions"));
    }
    for ((extension, id, revision), entry) in &snapshot.entries {
        let descriptor = &entry.descriptor;
        if &descriptor.extension != extension
            || &descriptor.id != id
            || &descriptor.implementation_revision != revision
            || descriptor.contract_version == 0
            || descriptor.registration_revision == 0
            || descriptor.registration_revision > snapshot.revision
        {
            return Err(Error::Config("invalid State registry snapshot".into()));
        }
        registry::validate_extension_id(extension)?;
        registry::validate_local_id(id)?;
        registry::validate_implementation_revision(revision)?;
        descriptor.contract.validate()?;
    }
    Ok(())
}

pub(crate) fn register_in<T: Send + Sync + 'static>(
    snapshot: &mut StateDefinitionSnapshot,
    extension: &str,
    id: &str,
    implementation_revision: &str,
    contract_version: u32,
    contract: StateContract,
    owner: Arc<T>,
) -> Result<NativeStateKey<T>> {
    registry::validate_extension_id(extension)?;
    registry::validate_local_id(id)?;
    registry::validate_implementation_revision(implementation_revision)?;
    contract.validate()?;
    if contract_version == 0 {
        return Err(Error::Config(
            "State contract version must be positive".into(),
        ));
    }
    let revision = next_revision(snapshot)?;
    let descriptor = StateDescriptor {
        extension: extension.to_owned(),
        id: id.to_owned(),
        implementation_revision: implementation_revision.to_owned(),
        contract_version,
        contract,
        registration_revision: revision,
    };
    let entry_key = entry_key(&descriptor);
    if snapshot.entries.contains_key(&entry_key) {
        return Err(Error::Conflict(
            "State implementation revision is already registered",
        ));
    }
    if snapshot.entries.len() >= MAX_STATE_DEFINITIONS {
        return Err(Error::Limit("too many registered State definitions"));
    }
    let registration = Arc::new(());
    snapshot.entries.insert(
        entry_key,
        StateEntry {
            descriptor: descriptor.clone(),
            registration: registration.clone(),
            implementation: NativeDefinition::from_arc(owner),
        },
    );
    snapshot.revision = revision;
    Ok(NativeStateKey {
        descriptor,
        registration,
        implementation: PhantomData,
    })
}

fn entry_in<'a, T: Send + Sync + 'static>(
    snapshot: &'a StateDefinitionSnapshot,
    key: &NativeStateKey<T>,
) -> Result<&'a StateEntry> {
    snapshot
        .entries
        .get(&entry_key(&key.descriptor))
        .filter(|entry| {
            entry.descriptor == key.descriptor
                && Arc::ptr_eq(&entry.registration, &key.registration)
        })
        .ok_or(Error::Denied("State registration unavailable"))
}

pub(crate) fn get_in<T: Send + Sync + 'static>(
    snapshot: &StateDefinitionSnapshot,
    key: &NativeStateKey<T>,
) -> Result<Arc<T>> {
    entry_in(snapshot, key)?.implementation.get()
}

pub(crate) fn descriptor_in<T: Send + Sync + 'static>(
    snapshot: &StateDefinitionSnapshot,
    key: &NativeStateKey<T>,
) -> Result<StateDescriptor> {
    Ok(entry_in(snapshot, key)?.descriptor.clone())
}

pub(crate) fn remove_in<T: Send + Sync + 'static>(
    snapshot: &mut StateDefinitionSnapshot,
    key: &NativeStateKey<T>,
) -> Result<()> {
    let entry = entry_in(snapshot, key)?;
    drop(entry.implementation.get::<T>()?);
    entry.implementation.require_idle()?;
    snapshot.revision = next_revision(snapshot)?;
    snapshot.entries.remove(&entry_key(&key.descriptor));
    Ok(())
}

fn list_in(snapshot: &StateDefinitionSnapshot) -> Vec<StateDescriptor> {
    snapshot
        .entries
        .values()
        .map(|entry| entry.descriptor.clone())
        .collect()
}

/// Native declaration facade over the original atomic definition root.
/// It retains owner handles without providing values, mutation or authority.
#[derive(Clone)]
pub struct StateRegistry {
    owner: Arc<StagedRegistry<DefinitionSnapshot>>,
}

pub struct StateRegistryReader {
    reader: publication::Reader<DefinitionSnapshot>,
    owner: std::sync::Weak<StagedRegistry<DefinitionSnapshot>>,
}

/// Exact, shareable durable registration fence. Holds neither a snapshot reader
/// nor authority over any values, and cannot keep the owning registry alive.
pub struct RegisteredState<T: Send + Sync + 'static> {
    fence: std::sync::Weak<publication::Publisher<DefinitionSnapshot>>,
    key: StateKey<T>,
}

impl<T: Send + Sync + 'static> RegisteredState<T> {
    pub fn descriptor(&self) -> &StateDescriptor {
        self.key.descriptor()
    }

    /// Fence a prepared commit against withdrawal; do not call application code.
    pub fn try_while_registered<R>(&self, commit: impl FnOnce() -> Result<R>) -> Result<R> {
        with_durable(&self.fence, &self.key, commit)
    }
}

fn with_durable<T: Send + Sync + 'static, R>(
    fence: &std::sync::Weak<publication::Publisher<DefinitionSnapshot>>,
    key: &StateKey<T>,
    commit: impl FnOnce() -> Result<R>,
) -> Result<R> {
    fence
        .upgrade()
        .ok_or(Error::Unavailable("State registry unavailable"))?
        .try_with_latest(|current| {
            entry_in(&current.value.states, &key.0)?;
            commit()
        })
}

impl Default for StateRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl StateRegistry {
    pub fn new() -> Self {
        ExtensionRegistry::new().states()
    }

    pub(crate) fn from_owner(owner: Arc<StagedRegistry<DefinitionSnapshot>>) -> Self {
        Self { owner }
    }

    pub fn revision(&self) -> Result<u64> {
        Ok(self.owner.current()?.value.states.revision)
    }

    pub fn reader(&self) -> Result<StateRegistryReader> {
        Ok(StateRegistryReader {
            reader: self.owner.reader_factory().reader()?,
            owner: Arc::downgrade(&self.owner),
        })
    }

    /// Select a durable registration without taking a thread-local reader.
    pub fn bind_durable<T: Send + Sync + 'static>(
        &self,
        key: &StateKey<T>,
    ) -> Result<RegisteredState<T>> {
        let fence = self.owner.commit_fence();
        with_durable(&fence, key, || Ok(()))?;
        Ok(RegisteredState {
            fence,
            key: key.clone(),
        })
    }

    /// Retain the exact original owner Arc; registration invokes no owner method.
    /// Use the root's `register` for an explicit expected publication revision.
    pub fn register<T: Send + Sync + 'static>(
        &self,
        extension: &str,
        id: &str,
        implementation_revision: &str,
        contract_version: u32,
        contract: StateContract,
        owner: Arc<T>,
    ) -> Result<NativeStateKey<T>> {
        let stage = self.owner.stage(
            None,
            |current, _| {
                let mut next = current.clone();
                let key = register_in(
                    &mut next.states,
                    extension,
                    id,
                    implementation_revision,
                    contract_version,
                    contract,
                    owner,
                )?;
                Ok((next, key))
            },
            |next| validate_snapshot(&next.states),
        )?;
        self.owner.publish(stage).map(|(_, key)| key)
    }

    pub fn get<T: Send + Sync + 'static>(&self, key: &NativeStateKey<T>) -> Result<Arc<T>> {
        get_in(&self.owner.current()?.value.states, key)
    }

    pub fn descriptor<T: Send + Sync + 'static>(
        &self,
        key: &NativeStateKey<T>,
    ) -> Result<StateDescriptor> {
        descriptor_in(&self.owner.current()?.value.states, key)
    }

    pub fn list(&self) -> Result<Vec<StateDescriptor>> {
        Ok(list_in(&self.owner.current()?.value.states))
    }

    /// Withdraw only this registered native handle after root facades, readers,
    /// snapshots and its original Arc/Weak users release custody. Aliases held
    /// inside `T`, logical state users and checkpoints remain the original owner's
    /// responsibility; withdrawal is not proof of physical state retirement.
    pub fn remove<T: Send + Sync + 'static>(
        &mut self,
        key: &NativeStateKey<T>,
        expected_revision: Option<u64>,
    ) -> Result<u64> {
        let owner = Arc::get_mut(&mut self.owner)
            .ok_or(Error::Conflict("State registry has live owners or readers"))?;
        let stage = owner.stage(
            None,
            |current, _| {
                require_revision(&current.states, expected_revision)?;
                let mut next = current.clone();
                remove_in(&mut next.states, key)?;
                let revision = next.states.revision;
                Ok((next, revision))
            },
            |next| validate_snapshot(&next.states),
        )?;
        owner.withdraw(stage).map(|(_, revision)| revision)
    }
}

impl StateRegistryReader {
    /// Fence a prepared Store commit against exact key withdrawal. The commit
    /// must not wait on another operation or call application code.
    pub fn try_while_registered<T: Send + Sync + 'static, R>(
        &self,
        key: &StateKey<T>,
        commit: impl FnOnce() -> Result<R>,
    ) -> Result<R> {
        self.owner
            .upgrade()
            .ok_or(Error::Unavailable("State registry unavailable"))?
            .try_with_latest(|current| {
                entry_in(&current.states, &key.0)?;
                commit()
            })
    }

    pub fn revision(&self) -> Result<u64> {
        Ok(self.reader.snapshot()?.value.states.revision)
    }

    pub fn get<T: Send + Sync + 'static>(&self, key: &NativeStateKey<T>) -> Result<Arc<T>> {
        get_in(&self.reader.snapshot()?.value.states, key)
    }

    pub fn descriptor<T: Send + Sync + 'static>(
        &self,
        key: &NativeStateKey<T>,
    ) -> Result<StateDescriptor> {
        descriptor_in(&self.reader.snapshot()?.value.states, key)
    }

    pub fn list(&self) -> Result<Vec<StateDescriptor>> {
        Ok(list_in(&self.reader.snapshot()?.value.states))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // The application owns this native state service. Neither Clone nor a
    // codec is required, and the registry exposes no operations on its values.
    struct OriginalOwner(Mutex<u64>);

    fn contract() -> StateContract {
        StateContract {
            owner: "fixture-owner".into(),
            namespace: "conversation".into(),
            key: "counter".into(),
            scope: StateScope::Agent,
            schema_version: 7,
            semantic_contract: "append-counter:1".into(),
        }
    }

    #[test]
    fn native_state_definitions_preserve_original_owner_and_exact_retained_custody() {
        let original = Arc::new(OriginalOwner(Mutex::new(11)));
        let weak = Arc::downgrade(&original);
        let root = ExtensionRegistry::new();
        let (event, first) = root
            .register("fixture", Some(0), |registration| {
                Ok((
                    registration.event_type::<u64>("accepted", 1)?,
                    registration.state("memory", "native:1", 1, contract(), original.clone())?,
                ))
            })
            .unwrap();
        let snapshot = root.snapshot().unwrap();
        assert_eq!(snapshot.revision(), 1);
        assert_eq!(snapshot.event_type(&event).unwrap().schema_version, 1);
        assert!(Arc::ptr_eq(&snapshot.state(&first).unwrap(), &original));
        assert_eq!(*original.0.lock().unwrap(), 11);
        assert_eq!(first.contract_version(), 1);
        assert_eq!(first.contract().schema_version, 7);
        assert_eq!(
            snapshot.state_descriptor(&first).unwrap(),
            *first.descriptor()
        );

        let mut states = root.states();
        let reader = states.reader().unwrap();
        root.event_types()
            .register_if::<u64>("fixture", "later", 1, Some(1))
            .unwrap();
        assert_eq!(root.revision().unwrap(), 2);
        assert_eq!(states.revision().unwrap(), 1);
        assert!(Arc::ptr_eq(&reader.get(&first).unwrap(), &original));

        // Equal state schema does not permit silently changing the semantic
        // declaration associated with this exact implementation revision.
        let mut changed = contract();
        changed.semantic_contract = "replace-counter:1".into();
        assert!(states
            .register(
                "fixture",
                "memory",
                "native:1",
                1,
                changed,
                original.clone()
            )
            .is_err());
        assert_eq!(reader.descriptor(&first).unwrap().contract, contract());
        let wrong_type = NativeStateKey::<String> {
            descriptor: first.descriptor.clone(),
            registration: first.registration.clone(),
            implementation: PhantomData,
        };
        assert!(snapshot.state(&wrong_type).is_err());

        let successor = Arc::new(OriginalOwner(Mutex::new(23)));
        let mut abandoned = None;
        assert!(root
            .register("fixture", Some(2), |registration| {
                abandoned = Some(registration.state(
                    "memory",
                    "native:2",
                    1,
                    contract(),
                    successor.clone(),
                )?);
                let mut invalid = contract();
                invalid.schema_version = 0;
                let _ = registration.state("invalid", "native:1", 1, invalid, original.clone());
                Ok(())
            })
            .is_err());
        assert_eq!(root.revision().unwrap(), 2);
        assert_eq!(states.revision().unwrap(), 1);
        let second = root
            .register("fixture", Some(2), |registration| {
                registration.state("memory", "native:2", 1, contract(), successor.clone())
            })
            .unwrap();
        let abandoned = abandoned.unwrap();
        assert_eq!(abandoned.descriptor(), second.descriptor());
        assert_ne!(abandoned, second);
        assert!(reader.get(&abandoned).is_err());
        assert!(snapshot.state(&second).is_err());
        assert!(Arc::ptr_eq(&reader.get(&second).unwrap(), &successor));
        assert_eq!(reader.list().unwrap().len(), 2);
        assert_eq!(reader.revision().unwrap(), 2);

        let foreign = StateRegistry::new();
        let foreign_key = foreign
            .register(
                "fixture",
                "memory",
                "native:1",
                1,
                contract(),
                original.clone(),
            )
            .unwrap();
        assert_eq!(foreign_key.descriptor(), first.descriptor());
        assert_ne!(foreign_key, first);
        assert!(snapshot.state(&foreign_key).is_err());
        assert!(foreign.get(&first).is_err());
        drop(foreign);

        let live = snapshot.state(&first).unwrap();
        assert!(states.remove(&first, Some(2)).is_err());
        drop(root);
        assert!(states.remove(&first, Some(2)).is_err());
        drop(reader);
        assert!(states.remove(&first, Some(2)).is_err());
        drop(snapshot);
        assert!(states.remove(&first, Some(2)).is_err());
        drop(live);
        assert!(states.remove(&first, Some(2)).is_err());
        drop(original);
        // Even a Weak created before registration retains the original owner.
        assert!(states.remove(&first, Some(2)).is_err());
        drop(weak);
        assert!(states.remove(&first, Some(1)).is_err());
        assert_eq!(states.remove(&first, Some(2)).unwrap(), 3);
        assert!(states.get(&first).is_err());
        assert!(Arc::ptr_eq(&states.get(&second).unwrap(), &successor));
        assert_eq!(*successor.0.lock().unwrap(), 23);
    }
}
