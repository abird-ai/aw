//! Exact native original-loop scheduling definitions over the existing ToolPolicy.
//!
//! Registration publishes inert definitions. Original Agent/TurnMachine and
//! ToolPolicyLifecycle retain execution and current authority. Stable
//! implementation revisions are trusted publisher declarations, never root clocks.

use crate::{
    extension_registry::{DefinitionSnapshot, ExtensionRegistry},
    publication,
    registry::{self, NativeDefinition, StagedRegistry},
    Error, Result, ToolParallelism,
};
use std::{collections::BTreeMap, fmt, sync::Arc};

const MAX_LOOP_STRATEGY_DEFINITIONS: usize = 1024;
const MAX_IMPLEMENTATION_REVISION_BYTES: usize = 256;

/// Immutable scheduling of the original Agent loop, never a replacement engine.
/// Budgets, tool grants, effect classification and receipts retain their owners.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopStrategy {
    parallelism: ToolParallelism,
}

impl LoopStrategy {
    pub fn new(parallelism: ToolParallelism) -> Result<Self> {
        Ok(Self {
            parallelism: parallelism.validate()?,
        })
    }

    pub const fn parallelism(&self) -> ToolParallelism {
        self.parallelism
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopStrategyDescriptor {
    pub extension: String,
    pub id: String,
    pub implementation_revision: String,
    pub contract_version: u32,
    pub registration_revision: u64,
}

/// Exact registration identity and native definition; possession grants no authority.
pub struct LoopStrategyKey {
    descriptor: LoopStrategyDescriptor,
    registration: Arc<()>,
}

impl Clone for LoopStrategyKey {
    fn clone(&self) -> Self {
        Self {
            descriptor: self.descriptor.clone(),
            registration: self.registration.clone(),
        }
    }
}

impl fmt::Debug for LoopStrategyKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoopStrategyKey")
            .field("descriptor", &self.descriptor)
            .finish_non_exhaustive()
    }
}

impl PartialEq for LoopStrategyKey {
    fn eq(&self, other: &Self) -> bool {
        self.descriptor == other.descriptor && Arc::ptr_eq(&self.registration, &other.registration)
    }
}
impl Eq for LoopStrategyKey {}

impl LoopStrategyKey {
    pub fn descriptor(&self) -> &LoopStrategyDescriptor {
        &self.descriptor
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

#[derive(Clone)]
struct LoopStrategyEntry {
    descriptor: LoopStrategyDescriptor,
    registration: Arc<()>,
    implementation: NativeDefinition,
}

#[derive(Clone, Default)]
pub(crate) struct LoopStrategySnapshot {
    pub(crate) revision: u64,
    entries: BTreeMap<(String, String, String), LoopStrategyEntry>,
}

fn validate_implementation_revision(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > MAX_IMPLEMENTATION_REVISION_BYTES
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-:".contains(&byte))
    {
        return Err(Error::Config(
            "LoopStrategy implementation revision requires 1..256 ASCII identifier bytes".into(),
        ));
    }
    Ok(())
}

fn entry_key(descriptor: &LoopStrategyDescriptor) -> (String, String, String) {
    (
        descriptor.extension.clone(),
        descriptor.id.clone(),
        descriptor.implementation_revision.clone(),
    )
}

fn require_revision(snapshot: &LoopStrategySnapshot, expected: Option<u64>) -> Result<()> {
    if expected.is_some_and(|revision| revision != snapshot.revision) {
        return Err(Error::Conflict("stale LoopStrategy registry revision"));
    }
    Ok(())
}

fn next_revision(snapshot: &LoopStrategySnapshot) -> Result<u64> {
    snapshot
        .revision
        .checked_add(1)
        .ok_or(Error::Limit("LoopStrategy registry revision exhausted"))
}

pub(crate) fn validate_snapshot(snapshot: &LoopStrategySnapshot) -> Result<()> {
    if snapshot.entries.len() > MAX_LOOP_STRATEGY_DEFINITIONS {
        return Err(Error::Limit("too many registered LoopStrategies"));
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
            return Err(Error::Config(
                "invalid LoopStrategy registry snapshot".into(),
            ));
        }
        registry::validate_extension_id(extension)?;
        registry::validate_local_id(id)?;
        validate_implementation_revision(revision)?;
    }
    Ok(())
}

pub(crate) fn register_in(
    snapshot: &mut LoopStrategySnapshot,
    extension: &str,
    id: &str,
    implementation_revision: &str,
    contract_version: u32,
    strategy: LoopStrategy,
) -> Result<LoopStrategyKey> {
    registry::validate_extension_id(extension)?;
    registry::validate_local_id(id)?;
    validate_implementation_revision(implementation_revision)?;
    if contract_version == 0 {
        return Err(Error::Config(
            "LoopStrategy contract version must be positive".into(),
        ));
    }
    let revision = next_revision(snapshot)?;
    let descriptor = LoopStrategyDescriptor {
        extension: extension.to_owned(),
        id: id.to_owned(),
        implementation_revision: implementation_revision.to_owned(),
        contract_version,
        registration_revision: revision,
    };
    let entry_key = entry_key(&descriptor);
    if snapshot.entries.contains_key(&entry_key) {
        return Err(Error::Conflict(
            "LoopStrategy revision is already registered",
        ));
    }
    if snapshot.entries.len() >= MAX_LOOP_STRATEGY_DEFINITIONS {
        return Err(Error::Limit("too many registered LoopStrategies"));
    }
    let registration = Arc::new(());
    snapshot.entries.insert(
        entry_key,
        LoopStrategyEntry {
            descriptor: descriptor.clone(),
            registration: registration.clone(),
            implementation: NativeDefinition::new(strategy),
        },
    );
    snapshot.revision = revision;
    Ok(LoopStrategyKey {
        descriptor,
        registration,
    })
}

fn entry_in<'a>(
    snapshot: &'a LoopStrategySnapshot,
    key: &LoopStrategyKey,
) -> Result<&'a LoopStrategyEntry> {
    snapshot
        .entries
        .get(&entry_key(&key.descriptor))
        .filter(|entry| {
            entry.descriptor == key.descriptor
                && Arc::ptr_eq(&entry.registration, &key.registration)
        })
        .ok_or(Error::Denied("LoopStrategy registration unavailable"))
}

pub(crate) fn get_in(
    snapshot: &LoopStrategySnapshot,
    key: &LoopStrategyKey,
) -> Result<Arc<LoopStrategy>> {
    entry_in(snapshot, key)?.implementation.get()
}

pub(crate) fn descriptor_in(
    snapshot: &LoopStrategySnapshot,
    key: &LoopStrategyKey,
) -> Result<LoopStrategyDescriptor> {
    Ok(entry_in(snapshot, key)?.descriptor.clone())
}

fn list_in(snapshot: &LoopStrategySnapshot) -> Vec<LoopStrategyDescriptor> {
    snapshot
        .entries
        .values()
        .map(|entry| entry.descriptor.clone())
        .collect()
}

/// One typed definition facade over the shared atomic publication root.
/// Distinct immutable implementation revisions can coexist under the same ID.
#[derive(Clone)]
pub struct LoopStrategyRegistry {
    owner: Arc<StagedRegistry<DefinitionSnapshot>>,
}

pub struct LoopStrategyRegistryReader {
    reader: publication::Reader<DefinitionSnapshot>,
    // A retained reader can resolve a native LoopStrategy later, so it participates in
    // the same conservative definition-withdrawal fence as an owned snapshot.
    _owner: std::sync::Weak<StagedRegistry<DefinitionSnapshot>>,
}

impl Default for LoopStrategyRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl LoopStrategyRegistry {
    pub fn new() -> Self {
        ExtensionRegistry::new().strategies()
    }

    pub(crate) fn from_owner(owner: Arc<StagedRegistry<DefinitionSnapshot>>) -> Self {
        Self { owner }
    }

    pub fn revision(&self) -> Result<u64> {
        Ok(self.owner.current()?.value.strategies.revision)
    }

    pub fn reader(&self) -> Result<LoopStrategyRegistryReader> {
        Ok(LoopStrategyRegistryReader {
            reader: self.owner.reader_factory().reader()?,
            _owner: Arc::downgrade(&self.owner),
        })
    }

    /// Register validated scheduling data without invoking any execution owner.
    /// The original Agent and ToolPolicy retain grants and effect admission.
    pub fn register(
        &self,
        extension: &str,
        id: &str,
        implementation_revision: &str,
        contract_version: u32,
        strategy: LoopStrategy,
    ) -> Result<LoopStrategyKey> {
        self.register_if(
            extension,
            id,
            implementation_revision,
            contract_version,
            strategy,
            None,
        )
    }

    /// The expected revision is local to this leaf, not the shared root.
    pub fn register_if(
        &self,
        extension: &str,
        id: &str,
        implementation_revision: &str,
        contract_version: u32,
        strategy: LoopStrategy,
        expected_revision: Option<u64>,
    ) -> Result<LoopStrategyKey> {
        let stage = self.owner.stage(
            None,
            |current, _| {
                require_revision(&current.strategies, expected_revision)?;
                let mut next = current.clone();
                let key = register_in(
                    &mut next.strategies,
                    extension,
                    id,
                    implementation_revision,
                    contract_version,
                    strategy,
                )?;
                Ok((next, key))
            },
            |next| validate_snapshot(&next.strategies),
        )?;
        self.owner.publish(stage).map(|(_, key)| key)
    }

    pub fn get(&self, key: &LoopStrategyKey) -> Result<Arc<LoopStrategy>> {
        get_in(&self.owner.current()?.value.strategies, key)
    }

    pub fn descriptor(&self, key: &LoopStrategyKey) -> Result<LoopStrategyDescriptor> {
        descriptor_in(&self.owner.current()?.value.strategies, key)
    }

    pub fn list(&self) -> Result<Vec<LoopStrategyDescriptor>> {
        Ok(list_in(&self.owner.current()?.value.strategies))
    }

    /// Withdraw an idle definition. Shared root facades, LoopStrategy readers, owned
    /// snapshots and retained native Arc/Weak handles must first release custody.
    /// Withdrawal never edits an installed Agent or changes its grants.
    pub fn remove(&mut self, key: &LoopStrategyKey, expected_revision: Option<u64>) -> Result<u64> {
        if Arc::get_mut(&mut self.owner).is_none() {
            return Err(Error::Conflict(
                "LoopStrategy registry has live owners or readers",
            ));
        }
        let stage = self.owner.stage(
            None,
            |current, _| {
                require_revision(&current.strategies, expected_revision)?;
                let entry = entry_in(&current.strategies, key)?;
                drop(entry.implementation.get::<LoopStrategy>()?);
                entry.implementation.require_idle()?;
                let revision = next_revision(&current.strategies)?;
                let mut next = current.clone();
                next.strategies.entries.remove(&entry_key(&key.descriptor));
                next.strategies.revision = revision;
                Ok((next, revision))
            },
            |next| validate_snapshot(&next.strategies),
        )?;
        self.owner.publish(stage).map(|(_, revision)| revision)
    }
}

impl LoopStrategyRegistryReader {
    pub fn revision(&self) -> Result<u64> {
        Ok(self.reader.snapshot()?.value.strategies.revision)
    }

    pub fn get(&self, key: &LoopStrategyKey) -> Result<Arc<LoopStrategy>> {
        get_in(&self.reader.snapshot()?.value.strategies, key)
    }

    pub fn descriptor(&self, key: &LoopStrategyKey) -> Result<LoopStrategyDescriptor> {
        descriptor_in(&self.reader.snapshot()?.value.strategies, key)
    }

    pub fn list(&self) -> Result<Vec<LoopStrategyDescriptor>> {
        Ok(list_in(&self.reader.snapshot()?.value.strategies))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strategy(reads: usize) -> LoopStrategy {
        LoopStrategy::new(ToolParallelism {
            max_parallel_reads: reads,
            allow_parallel_shell: false,
            max_parallel_shell: 1,
        })
        .unwrap()
    }

    #[test]
    fn exact_loop_strategies_share_publication_and_native_retirement() {
        assert!(LoopStrategy::new(ToolParallelism {
            max_parallel_reads: 0,
            ..ToolParallelism::default()
        })
        .is_err());
        assert!(LoopStrategy::new(ToolParallelism {
            max_parallel_shell: 129,
            ..ToolParallelism::default()
        })
        .is_err());

        let root = ExtensionRegistry::new();
        let (event, serial) = root
            .register("fixture", Some(0), |entry| {
                Ok((
                    entry.event_type::<u64>("accepted", 1)?,
                    entry.loop_strategy("loop", "serial:1", 1, strategy(1))?,
                ))
            })
            .unwrap();
        let snapshot = root.snapshot().unwrap();
        assert_eq!(snapshot.revision(), 1);
        assert_eq!(
            snapshot.event_type(&event).unwrap().registration_revision,
            1
        );
        assert_eq!(
            snapshot.loop_strategy_descriptor(&serial).unwrap(),
            *serial.descriptor()
        );
        let live = snapshot.loop_strategy(&serial).unwrap();
        assert_eq!(live.parallelism(), strategy(1).parallelism());

        let mut strategies = root.strategies();
        let reader = strategies.reader().unwrap();
        let parallel = strategies
            .register_if("fixture", "loop", "parallel:1", 1, strategy(2), Some(1))
            .unwrap();
        assert_eq!(root.revision().unwrap(), 2);
        assert_eq!(reader.revision().unwrap(), 2);
        assert_eq!(reader.list().unwrap().len(), 2);
        assert_eq!(
            reader
                .get(&parallel)
                .unwrap()
                .parallelism()
                .max_parallel_reads,
            2
        );
        assert!(snapshot.loop_strategy(&parallel).is_err());
        assert!(strategies
            .register("fixture", "loop", "parallel:1", 1, strategy(3))
            .is_err());
        assert!(strategies
            .register_if("fixture", "loop", "parallel:2", 1, strategy(3), Some(1))
            .is_err());

        let foreign = LoopStrategyRegistry::new();
        let foreign_key = foreign
            .register("fixture", "loop", "serial:1", 1, strategy(1))
            .unwrap();
        assert_eq!(foreign_key.descriptor(), serial.descriptor());
        assert_ne!(foreign_key, serial);
        assert!(snapshot.loop_strategy(&foreign_key).is_err());

        let mut abandoned = None;
        assert!(root
            .register("fixture", Some(2), |entry| {
                abandoned = Some(entry.loop_strategy("loop", "parallel:2", 1, strategy(3))?);
                let _ = entry.event_type::<u64>("invalid id", 1);
                Ok(())
            })
            .is_err());
        assert_eq!(root.revision().unwrap(), 2);
        let third = strategies
            .register("fixture", "loop", "parallel:2", 1, strategy(3))
            .unwrap();
        let abandoned = abandoned.unwrap();
        assert_eq!(abandoned.descriptor(), third.descriptor());
        assert_ne!(abandoned, third);
        assert!(reader.get(&abandoned).is_err());

        let weak = Arc::downgrade(&live);
        assert!(strategies.remove(&serial, Some(3)).is_err());
        drop(root);
        drop(reader);
        assert!(strategies.remove(&serial, Some(3)).is_err());
        drop(snapshot);
        assert!(strategies.remove(&serial, Some(3)).is_err());
        drop(live);
        assert!(strategies.remove(&serial, Some(3)).is_err());
        drop(weak);
        assert!(strategies.remove(&serial, Some(2)).is_err());
        assert_eq!(strategies.remove(&serial, Some(3)).unwrap(), 4);
        assert!(strategies.get(&serial).is_err());
        assert_eq!(
            strategies
                .get(&parallel)
                .unwrap()
                .parallelism()
                .max_parallel_reads,
            2
        );
    }
}
