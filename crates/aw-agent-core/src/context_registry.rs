//! Exact native Context definitions over the original [`ContextProgram`] contract.
//!
//! Registration publishes inert definitions. Original Agent preparation and
//! ContextFlow admission retain capture, bounds, provenance and authority. Stable
//! implementation revisions are trusted publisher declarations, never root clocks.

use crate::{
    extension_registry::{DefinitionSnapshot, ExtensionRegistry},
    publication,
    registry::{self, NativeDefinition, StagedRegistry},
    ContextProgram, Error, Result,
};
use std::{collections::BTreeMap, fmt, marker::PhantomData, sync::Arc};

const MAX_CONTEXT_PROGRAM_DEFINITIONS: usize = 1024;
const MAX_IMPLEMENTATION_REVISION_BYTES: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextProgramDescriptor {
    pub extension: String,
    pub id: String,
    pub implementation_revision: String,
    pub contract_version: u32,
    pub registration_revision: u64,
}

/// Exact registration identity and native type; possession grants no authority.
pub struct ContextProgramKey<P: ContextProgram + 'static> {
    descriptor: ContextProgramDescriptor,
    registration: Arc<()>,
    implementation: PhantomData<fn() -> P>,
}

impl<P: ContextProgram + 'static> Clone for ContextProgramKey<P> {
    fn clone(&self) -> Self {
        Self {
            descriptor: self.descriptor.clone(),
            registration: self.registration.clone(),
            implementation: PhantomData,
        }
    }
}

impl<P: ContextProgram + 'static> fmt::Debug for ContextProgramKey<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ContextProgramKey")
            .field("descriptor", &self.descriptor)
            .finish_non_exhaustive()
    }
}

impl<P: ContextProgram + 'static> PartialEq for ContextProgramKey<P> {
    fn eq(&self, other: &Self) -> bool {
        self.descriptor == other.descriptor && Arc::ptr_eq(&self.registration, &other.registration)
    }
}
impl<P: ContextProgram + 'static> Eq for ContextProgramKey<P> {}

impl<P: ContextProgram + 'static> ContextProgramKey<P> {
    pub fn descriptor(&self) -> &ContextProgramDescriptor {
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
struct ContextProgramEntry {
    descriptor: ContextProgramDescriptor,
    registration: Arc<()>,
    implementation: NativeDefinition,
}

#[derive(Clone, Default)]
pub(crate) struct ContextProgramSnapshot {
    pub(crate) revision: u64,
    entries: BTreeMap<(String, String, String), ContextProgramEntry>,
}

fn validate_implementation_revision(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > MAX_IMPLEMENTATION_REVISION_BYTES
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-:".contains(&byte))
    {
        return Err(Error::Config(
            "ContextProgram implementation revision requires 1..256 ASCII identifier bytes".into(),
        ));
    }
    Ok(())
}

fn entry_key(descriptor: &ContextProgramDescriptor) -> (String, String, String) {
    (
        descriptor.extension.clone(),
        descriptor.id.clone(),
        descriptor.implementation_revision.clone(),
    )
}

fn require_revision(snapshot: &ContextProgramSnapshot, expected: Option<u64>) -> Result<()> {
    if expected.is_some_and(|revision| revision != snapshot.revision) {
        return Err(Error::Conflict("stale ContextProgram registry revision"));
    }
    Ok(())
}

fn next_revision(snapshot: &ContextProgramSnapshot) -> Result<u64> {
    snapshot
        .revision
        .checked_add(1)
        .ok_or(Error::Limit("ContextProgram registry revision exhausted"))
}

pub(crate) fn validate_snapshot(snapshot: &ContextProgramSnapshot) -> Result<()> {
    if snapshot.entries.len() > MAX_CONTEXT_PROGRAM_DEFINITIONS {
        return Err(Error::Limit("too many registered ContextPrograms"));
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
                "invalid ContextProgram registry snapshot".into(),
            ));
        }
        registry::validate_extension_id(extension)?;
        registry::validate_local_id(id)?;
        validate_implementation_revision(revision)?;
    }
    Ok(())
}

pub(crate) fn register_in<P: ContextProgram + 'static>(
    snapshot: &mut ContextProgramSnapshot,
    extension: &str,
    id: &str,
    implementation_revision: &str,
    contract_version: u32,
    context: P,
) -> Result<ContextProgramKey<P>> {
    registry::validate_extension_id(extension)?;
    registry::validate_local_id(id)?;
    validate_implementation_revision(implementation_revision)?;
    if contract_version == 0 {
        return Err(Error::Config(
            "ContextProgram contract version must be positive".into(),
        ));
    }
    let revision = next_revision(snapshot)?;
    let descriptor = ContextProgramDescriptor {
        extension: extension.to_owned(),
        id: id.to_owned(),
        implementation_revision: implementation_revision.to_owned(),
        contract_version,
        registration_revision: revision,
    };
    let entry_key = entry_key(&descriptor);
    if snapshot.entries.contains_key(&entry_key) {
        return Err(Error::Conflict(
            "ContextProgram revision is already registered",
        ));
    }
    if snapshot.entries.len() >= MAX_CONTEXT_PROGRAM_DEFINITIONS {
        return Err(Error::Limit("too many registered ContextPrograms"));
    }
    let registration = Arc::new(());
    snapshot.entries.insert(
        entry_key,
        ContextProgramEntry {
            descriptor: descriptor.clone(),
            registration: registration.clone(),
            implementation: NativeDefinition::new(context),
        },
    );
    snapshot.revision = revision;
    Ok(ContextProgramKey {
        descriptor,
        registration,
        implementation: PhantomData,
    })
}

fn entry_in<'a, P: ContextProgram + 'static>(
    snapshot: &'a ContextProgramSnapshot,
    key: &ContextProgramKey<P>,
) -> Result<&'a ContextProgramEntry> {
    snapshot
        .entries
        .get(&entry_key(&key.descriptor))
        .filter(|entry| {
            entry.descriptor == key.descriptor
                && Arc::ptr_eq(&entry.registration, &key.registration)
        })
        .ok_or(Error::Denied("ContextProgram registration unavailable"))
}

pub(crate) fn get_in<P: ContextProgram + 'static>(
    snapshot: &ContextProgramSnapshot,
    key: &ContextProgramKey<P>,
) -> Result<Arc<P>> {
    entry_in(snapshot, key)?.implementation.get()
}

pub(crate) fn descriptor_in<P: ContextProgram + 'static>(
    snapshot: &ContextProgramSnapshot,
    key: &ContextProgramKey<P>,
) -> Result<ContextProgramDescriptor> {
    Ok(entry_in(snapshot, key)?.descriptor.clone())
}

fn list_in(snapshot: &ContextProgramSnapshot) -> Vec<ContextProgramDescriptor> {
    snapshot
        .entries
        .values()
        .map(|entry| entry.descriptor.clone())
        .collect()
}

/// One typed definition facade over the shared atomic publication root.
/// Distinct immutable implementation revisions can coexist under the same ID.
#[derive(Clone)]
pub struct ContextProgramRegistry {
    owner: Arc<StagedRegistry<DefinitionSnapshot>>,
}

pub struct ContextProgramRegistryReader {
    reader: publication::Reader<DefinitionSnapshot>,
    // A retained reader can resolve a native ContextProgram later, so it participates in
    // the same conservative definition-withdrawal fence as an owned snapshot.
    _owner: std::sync::Weak<StagedRegistry<DefinitionSnapshot>>,
}

impl Default for ContextProgramRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ContextProgramRegistry {
    pub fn new() -> Self {
        ExtensionRegistry::new().contexts()
    }

    pub(crate) fn from_owner(owner: Arc<StagedRegistry<DefinitionSnapshot>>) -> Self {
        Self { owner }
    }

    pub fn revision(&self) -> Result<u64> {
        Ok(self.owner.current()?.value.contexts.revision)
    }

    pub fn reader(&self) -> Result<ContextProgramRegistryReader> {
        Ok(ContextProgramRegistryReader {
            reader: self.owner.reader_factory().reader()?,
            _owner: Arc::downgrade(&self.owner),
        })
    }

    /// Register an exact native definition without invoking any ContextProgram methods.
    /// The original Agent and ContextFlow still authorize and validate each projection.
    pub fn register<P: ContextProgram + 'static>(
        &self,
        extension: &str,
        id: &str,
        implementation_revision: &str,
        contract_version: u32,
        context: P,
    ) -> Result<ContextProgramKey<P>> {
        self.register_if(
            extension,
            id,
            implementation_revision,
            contract_version,
            context,
            None,
        )
    }

    /// The expected revision is local to this leaf, not the shared root.
    pub fn register_if<P: ContextProgram + 'static>(
        &self,
        extension: &str,
        id: &str,
        implementation_revision: &str,
        contract_version: u32,
        context: P,
        expected_revision: Option<u64>,
    ) -> Result<ContextProgramKey<P>> {
        let stage = self.owner.stage(
            None,
            |current, _| {
                require_revision(&current.contexts, expected_revision)?;
                let mut next = current.clone();
                let key = register_in(
                    &mut next.contexts,
                    extension,
                    id,
                    implementation_revision,
                    contract_version,
                    context,
                )?;
                Ok((next, key))
            },
            |next| validate_snapshot(&next.contexts),
        )?;
        self.owner.publish(stage).map(|(_, key)| key)
    }

    pub fn get<P: ContextProgram + 'static>(&self, key: &ContextProgramKey<P>) -> Result<Arc<P>> {
        get_in(&self.owner.current()?.value.contexts, key)
    }

    pub fn descriptor<P: ContextProgram + 'static>(
        &self,
        key: &ContextProgramKey<P>,
    ) -> Result<ContextProgramDescriptor> {
        descriptor_in(&self.owner.current()?.value.contexts, key)
    }

    pub fn list(&self) -> Result<Vec<ContextProgramDescriptor>> {
        Ok(list_in(&self.owner.current()?.value.contexts))
    }

    /// Withdraw an idle definition. Shared root facades, ContextProgram readers, owned
    /// snapshots and retained native Arc/Weak handles must first release custody.
    /// Withdrawal never edits an installed Agent or changes its grants.
    pub fn remove<P: ContextProgram + 'static>(
        &mut self,
        key: &ContextProgramKey<P>,
        expected_revision: Option<u64>,
    ) -> Result<u64> {
        if Arc::get_mut(&mut self.owner).is_none() {
            return Err(Error::Conflict(
                "ContextProgram registry has live owners or readers",
            ));
        }
        let stage = self.owner.stage(
            None,
            |current, _| {
                require_revision(&current.contexts, expected_revision)?;
                let entry = entry_in(&current.contexts, key)?;
                drop(entry.implementation.get::<P>()?);
                entry.implementation.require_idle()?;
                let revision = next_revision(&current.contexts)?;
                let mut next = current.clone();
                next.contexts.entries.remove(&entry_key(&key.descriptor));
                next.contexts.revision = revision;
                Ok((next, revision))
            },
            |next| validate_snapshot(&next.contexts),
        )?;
        self.owner.publish(stage).map(|(_, revision)| revision)
    }
}

impl ContextProgramRegistryReader {
    pub fn revision(&self) -> Result<u64> {
        Ok(self.reader.snapshot()?.value.contexts.revision)
    }

    pub fn get<P: ContextProgram + 'static>(&self, key: &ContextProgramKey<P>) -> Result<Arc<P>> {
        get_in(&self.reader.snapshot()?.value.contexts, key)
    }

    pub fn descriptor<P: ContextProgram + 'static>(
        &self,
        key: &ContextProgramKey<P>,
    ) -> Result<ContextProgramDescriptor> {
        descriptor_in(&self.reader.snapshot()?.value.contexts, key)
    }

    pub fn list(&self) -> Result<Vec<ContextProgramDescriptor>> {
        Ok(list_in(&self.reader.snapshot()?.value.contexts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Prefix(&'static str);
    impl ContextProgram for Prefix {
        fn project<'a>(&'a self, _: crate::ContextInput<'a>) -> crate::ContextFuture<'a> {
            Box::pin(async { Ok(crate::ContextProjection::default()) })
        }
    }

    #[test]
    fn exact_context_revisions_share_atomic_publication_and_native_retirement() {
        let root = ExtensionRegistry::new();
        let (event, first) = root
            .register("fixture", Some(0), |registration| {
                Ok((
                    registration.event_type::<u64>("accepted", 1)?,
                    registration.context("prefix", "release:1", 1, Prefix("one"))?,
                ))
            })
            .unwrap();
        let snapshot = root.snapshot().unwrap();
        assert_eq!(snapshot.revision(), 1);
        assert_eq!(
            snapshot.event_type(&event).unwrap().registration_revision,
            1
        );
        assert_eq!(snapshot.context(&first).unwrap().0, "one");
        assert_eq!(
            snapshot.context_descriptor(&first).unwrap(),
            *first.descriptor()
        );

        let mut contexts = root.contexts();
        let reader = contexts.reader().unwrap();
        let second = contexts
            .register_if("fixture", "prefix", "release:2", 1, Prefix("two"), Some(1))
            .unwrap();
        assert_eq!(root.revision().unwrap(), 2);
        assert_eq!(contexts.revision().unwrap(), 2);
        assert_eq!(root.event_types().revision().unwrap(), 1);
        assert_eq!(reader.revision().unwrap(), 2);
        assert_eq!(reader.list().unwrap().len(), 2);
        assert_eq!(reader.get(&first).unwrap().0, "one");
        assert_eq!(reader.get(&second).unwrap().0, "two");
        assert!(snapshot.context(&second).is_err());
        assert!(contexts
            .register("fixture", "prefix", "release:2", 2, Prefix("duplicate"))
            .is_err());
        assert!(contexts
            .register_if(
                "fixture",
                "prefix",
                "release:3",
                1,
                Prefix("stale"),
                Some(1)
            )
            .is_err());
        for revision in ["", "white space", "non-ascii-é"] {
            assert!(contexts
                .register("fixture", "prefix", revision, 1, Prefix("invalid"))
                .is_err());
        }
        assert!(contexts
            .register(
                "fixture",
                "prefix",
                &"a".repeat(257),
                1,
                Prefix("oversized")
            )
            .is_err());
        assert!(contexts
            .register("fixture", "prefix", "release:3", 0, Prefix("invalid"))
            .is_err());
        assert_eq!(root.revision().unwrap(), 2);

        // An ignored contribution error poisons the whole root stage. Retrying
        // identical metadata cannot make its abandoned native key usable.
        let mut abandoned = None;
        assert!(root
            .register("fixture", Some(2), |registration| {
                abandoned = Some(registration.context("prefix", "release:3", 1, Prefix("lost"))?);
                let _ = registration.event_type::<u64>("invalid id", 1);
                Ok(())
            })
            .is_err());
        let third = contexts
            .register_if(
                "fixture",
                "prefix",
                "release:3",
                1,
                Prefix("three"),
                Some(2),
            )
            .unwrap();
        let abandoned = abandoned.unwrap();
        assert_eq!(abandoned.descriptor(), third.descriptor());
        assert_ne!(abandoned, third);
        assert!(reader.get(&abandoned).is_err());
        assert_eq!(reader.get(&third).unwrap().0, "three");

        let foreign = ContextProgramRegistry::new();
        let foreign_key = foreign
            .register("fixture", "prefix", "release:1", 1, Prefix("foreign"))
            .unwrap();
        assert_eq!(foreign_key.descriptor(), first.descriptor());
        assert_ne!(foreign_key, first);
        assert!(snapshot.context(&foreign_key).is_err());
        assert!(foreign.get(&first).is_err());

        // The final root CAS also fences a concurrent leaf publication, even
        // when both successors chose the exact same name and leaf revision.
        let concurrent = root.clone();
        let mut raced = None;
        assert!(root
            .register("fixture", Some(3), |registration| {
                raced = Some(registration.context("prefix", "release:4", 1, Prefix("lost"))?);
                concurrent.contexts().register(
                    "fixture",
                    "prefix",
                    "release:4",
                    1,
                    Prefix("winner"),
                )?;
                Ok(())
            })
            .is_err());
        assert_eq!(root.revision().unwrap(), 4);
        assert_eq!(contexts.list().unwrap().len(), 4);
        assert!(reader.get(&raced.unwrap()).is_err());
        assert_eq!(reader.descriptor(&first).unwrap(), *first.descriptor());

        let live = snapshot.context(&first).unwrap();
        let weak = Arc::downgrade(&live);
        assert!(contexts.remove(&first, Some(4)).is_err());
        drop(concurrent);
        drop(root);
        assert!(contexts.remove(&first, Some(4)).is_err());
        drop(reader);
        assert!(contexts.remove(&first, Some(4)).is_err());
        assert_eq!(snapshot.context(&first).unwrap().0, "one");
        drop(snapshot);
        assert!(contexts.remove(&first, Some(4)).is_err());
        drop(live);
        assert!(contexts.remove(&first, Some(4)).is_err());
        drop(weak);
        assert!(contexts.remove(&first, Some(3)).is_err());
        assert_eq!(contexts.remove(&first, Some(4)).unwrap(), 5);
        assert!(contexts.get(&first).is_err());
        assert_eq!(contexts.get(&second).unwrap().0, "two");
    }
}
