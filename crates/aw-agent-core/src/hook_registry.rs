//! Exact native Hook definitions over the existing [`Extension`] contract.
//!
//! Registration publishes inert definitions. The original Agent owns ordered
//! dispatch, deadlines, cancellation, validation and authority. Stable native
//! revision labels are supplied by the trusted publisher, never synthesized
//! from a registry publication generation.

use crate::{
    extension_registry::{DefinitionSnapshot, ExtensionRegistry},
    publication,
    registry::{self, NativeDefinition, StagedRegistry},
    Error, Extension, Result,
};
use std::{collections::BTreeMap, fmt, marker::PhantomData, sync::Arc};

const MAX_HOOK_DEFINITIONS: usize = 1024;
const MAX_IMPLEMENTATION_REVISION_BYTES: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HookDescriptor {
    pub extension: String,
    pub id: String,
    pub implementation_revision: String,
    pub schema_version: u32,
    pub registration_revision: u64,
}

/// Exact registration identity and native type; possession grants no authority.
pub struct HookKey<H: Extension + 'static> {
    descriptor: HookDescriptor,
    registration: Arc<()>,
    implementation: PhantomData<fn() -> H>,
}

impl<H: Extension + 'static> Clone for HookKey<H> {
    fn clone(&self) -> Self {
        Self {
            descriptor: self.descriptor.clone(),
            registration: self.registration.clone(),
            implementation: PhantomData,
        }
    }
}

impl<H: Extension + 'static> fmt::Debug for HookKey<H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HookKey")
            .field("descriptor", &self.descriptor)
            .finish_non_exhaustive()
    }
}

impl<H: Extension + 'static> PartialEq for HookKey<H> {
    fn eq(&self, other: &Self) -> bool {
        self.descriptor == other.descriptor && Arc::ptr_eq(&self.registration, &other.registration)
    }
}
impl<H: Extension + 'static> Eq for HookKey<H> {}

impl<H: Extension + 'static> HookKey<H> {
    pub fn descriptor(&self) -> &HookDescriptor {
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

    pub const fn schema_version(&self) -> u32 {
        self.descriptor.schema_version
    }

    pub const fn registration_revision(&self) -> u64 {
        self.descriptor.registration_revision
    }
}

#[derive(Clone)]
struct HookEntry {
    descriptor: HookDescriptor,
    registration: Arc<()>,
    implementation: NativeDefinition,
}

#[derive(Clone, Default)]
pub(crate) struct HookSnapshot {
    pub(crate) revision: u64,
    entries: BTreeMap<(String, String, String), HookEntry>,
}

fn validate_implementation_revision(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > MAX_IMPLEMENTATION_REVISION_BYTES
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-:".contains(&byte))
    {
        return Err(Error::Config(
            "Hook implementation revision requires 1..256 ASCII identifier bytes".into(),
        ));
    }
    Ok(())
}

fn entry_key(descriptor: &HookDescriptor) -> (String, String, String) {
    (
        descriptor.extension.clone(),
        descriptor.id.clone(),
        descriptor.implementation_revision.clone(),
    )
}

fn require_revision(snapshot: &HookSnapshot, expected: Option<u64>) -> Result<()> {
    if expected.is_some_and(|revision| revision != snapshot.revision) {
        return Err(Error::Conflict("stale Hook registry revision"));
    }
    Ok(())
}

fn next_revision(snapshot: &HookSnapshot) -> Result<u64> {
    snapshot
        .revision
        .checked_add(1)
        .ok_or(Error::Limit("Hook registry revision exhausted"))
}

pub(crate) fn validate_snapshot(snapshot: &HookSnapshot) -> Result<()> {
    if snapshot.entries.len() > MAX_HOOK_DEFINITIONS {
        return Err(Error::Limit("too many registered Hooks"));
    }
    for ((extension, id, revision), entry) in &snapshot.entries {
        let descriptor = &entry.descriptor;
        if &descriptor.extension != extension
            || &descriptor.id != id
            || &descriptor.implementation_revision != revision
            || descriptor.schema_version == 0
            || descriptor.registration_revision == 0
            || descriptor.registration_revision > snapshot.revision
        {
            return Err(Error::Config("invalid Hook registry snapshot".into()));
        }
        registry::validate_extension_id(extension)?;
        registry::validate_local_id(id)?;
        validate_implementation_revision(revision)?;
    }
    Ok(())
}

pub(crate) fn register_in<H: Extension + 'static>(
    snapshot: &mut HookSnapshot,
    extension: &str,
    id: &str,
    implementation_revision: &str,
    schema_version: u32,
    hook: H,
) -> Result<HookKey<H>> {
    registry::validate_extension_id(extension)?;
    registry::validate_local_id(id)?;
    validate_implementation_revision(implementation_revision)?;
    if schema_version == 0 {
        return Err(Error::Config("Hook schema version must be positive".into()));
    }
    let revision = next_revision(snapshot)?;
    let descriptor = HookDescriptor {
        extension: extension.to_owned(),
        id: id.to_owned(),
        implementation_revision: implementation_revision.to_owned(),
        schema_version,
        registration_revision: revision,
    };
    let entry_key = entry_key(&descriptor);
    if snapshot.entries.contains_key(&entry_key) {
        return Err(Error::Conflict("Hook revision is already registered"));
    }
    if snapshot.entries.len() >= MAX_HOOK_DEFINITIONS {
        return Err(Error::Limit("too many registered Hooks"));
    }
    let registration = Arc::new(());
    snapshot.entries.insert(
        entry_key,
        HookEntry {
            descriptor: descriptor.clone(),
            registration: registration.clone(),
            implementation: NativeDefinition::new(hook),
        },
    );
    snapshot.revision = revision;
    Ok(HookKey {
        descriptor,
        registration,
        implementation: PhantomData,
    })
}

fn entry_in<'a, H: Extension + 'static>(
    snapshot: &'a HookSnapshot,
    key: &HookKey<H>,
) -> Result<&'a HookEntry> {
    snapshot
        .entries
        .get(&entry_key(&key.descriptor))
        .filter(|entry| {
            entry.descriptor == key.descriptor
                && Arc::ptr_eq(&entry.registration, &key.registration)
        })
        .ok_or(Error::Denied("Hook registration unavailable"))
}

pub(crate) fn get_in<H: Extension + 'static>(
    snapshot: &HookSnapshot,
    key: &HookKey<H>,
) -> Result<Arc<H>> {
    entry_in(snapshot, key)?.implementation.get()
}

pub(crate) fn descriptor_in<H: Extension + 'static>(
    snapshot: &HookSnapshot,
    key: &HookKey<H>,
) -> Result<HookDescriptor> {
    Ok(entry_in(snapshot, key)?.descriptor.clone())
}

fn list_in(snapshot: &HookSnapshot) -> Vec<HookDescriptor> {
    snapshot
        .entries
        .values()
        .map(|entry| entry.descriptor.clone())
        .collect()
}

/// One typed definition facade over the shared atomic publication root.
/// Distinct immutable implementation revisions can coexist under the same ID.
#[derive(Clone)]
pub struct HookRegistry {
    owner: Arc<StagedRegistry<DefinitionSnapshot>>,
}

pub struct HookRegistryReader {
    reader: publication::Reader<DefinitionSnapshot>,
    // A retained reader can resolve a native Hook later, so it participates in
    // the same conservative definition-withdrawal fence as an owned snapshot.
    _owner: std::sync::Weak<StagedRegistry<DefinitionSnapshot>>,
}

impl Default for HookRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl HookRegistry {
    pub fn new() -> Self {
        ExtensionRegistry::new().hooks()
    }

    pub(crate) fn from_owner(owner: Arc<StagedRegistry<DefinitionSnapshot>>) -> Self {
        Self { owner }
    }

    pub fn revision(&self) -> Result<u64> {
        Ok(self.owner.current()?.value.hooks.revision)
    }

    pub fn reader(&self) -> Result<HookRegistryReader> {
        Ok(HookRegistryReader {
            reader: self.owner.reader_factory().reader()?,
            _owner: Arc::downgrade(&self.owner),
        })
    }

    /// Register an exact native definition without invoking any Hook methods.
    /// The original Agent still validates its installed extension chain.
    pub fn register<H: Extension + 'static>(
        &self,
        extension: &str,
        id: &str,
        implementation_revision: &str,
        schema_version: u32,
        hook: H,
    ) -> Result<HookKey<H>> {
        self.register_if(
            extension,
            id,
            implementation_revision,
            schema_version,
            hook,
            None,
        )
    }

    /// The expected revision is local to this leaf, not the shared root.
    pub fn register_if<H: Extension + 'static>(
        &self,
        extension: &str,
        id: &str,
        implementation_revision: &str,
        schema_version: u32,
        hook: H,
        expected_revision: Option<u64>,
    ) -> Result<HookKey<H>> {
        let stage = self.owner.stage(
            None,
            |current, _| {
                require_revision(&current.hooks, expected_revision)?;
                let mut next = current.clone();
                let key = register_in(
                    &mut next.hooks,
                    extension,
                    id,
                    implementation_revision,
                    schema_version,
                    hook,
                )?;
                Ok((next, key))
            },
            |next| validate_snapshot(&next.hooks),
        )?;
        self.owner.publish(stage).map(|(_, key)| key)
    }

    pub fn get<H: Extension + 'static>(&self, key: &HookKey<H>) -> Result<Arc<H>> {
        get_in(&self.owner.current()?.value.hooks, key)
    }

    pub fn descriptor<H: Extension + 'static>(&self, key: &HookKey<H>) -> Result<HookDescriptor> {
        descriptor_in(&self.owner.current()?.value.hooks, key)
    }

    pub fn list(&self) -> Result<Vec<HookDescriptor>> {
        Ok(list_in(&self.owner.current()?.value.hooks))
    }

    /// Withdraw an idle definition. Shared root facades, Hook readers, owned
    /// snapshots and retained native Arc/Weak handles must first release custody.
    /// Withdrawal never edits an installed Agent or changes its grants.
    pub fn remove<H: Extension + 'static>(
        &mut self,
        key: &HookKey<H>,
        expected_revision: Option<u64>,
    ) -> Result<u64> {
        if Arc::get_mut(&mut self.owner).is_none() {
            return Err(Error::Conflict("Hook registry has live owners or readers"));
        }
        let stage = self.owner.stage(
            None,
            |current, _| {
                require_revision(&current.hooks, expected_revision)?;
                let entry = entry_in(&current.hooks, key)?;
                drop(entry.implementation.get::<H>()?);
                entry.implementation.require_idle()?;
                let revision = next_revision(&current.hooks)?;
                let mut next = current.clone();
                next.hooks.entries.remove(&entry_key(&key.descriptor));
                next.hooks.revision = revision;
                Ok((next, revision))
            },
            |next| validate_snapshot(&next.hooks),
        )?;
        self.owner.publish(stage).map(|(_, revision)| revision)
    }
}

impl HookRegistryReader {
    pub fn revision(&self) -> Result<u64> {
        Ok(self.reader.snapshot()?.value.hooks.revision)
    }

    pub fn get<H: Extension + 'static>(&self, key: &HookKey<H>) -> Result<Arc<H>> {
        get_in(&self.reader.snapshot()?.value.hooks, key)
    }

    pub fn descriptor<H: Extension + 'static>(&self, key: &HookKey<H>) -> Result<HookDescriptor> {
        descriptor_in(&self.reader.snapshot()?.value.hooks, key)
    }

    pub fn list(&self) -> Result<Vec<HookDescriptor>> {
        Ok(list_in(&self.reader.snapshot()?.value.hooks))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Prefix(&'static str);
    impl Extension for Prefix {
        fn name(&self) -> &str {
            "fixture-prefix"
        }
    }

    #[test]
    fn exact_hook_revisions_share_atomic_publication_and_native_retirement() {
        let root = ExtensionRegistry::new();
        let (event, first) = root
            .register("fixture", Some(0), |registration| {
                Ok((
                    registration.event_type::<u64>("accepted", 1)?,
                    registration.hook("prefix", "release:1", 1, Prefix("one"))?,
                ))
            })
            .unwrap();
        let snapshot = root.snapshot().unwrap();
        assert_eq!(snapshot.revision(), 1);
        assert_eq!(
            snapshot.event_type(&event).unwrap().registration_revision,
            1
        );
        assert_eq!(snapshot.hook(&first).unwrap().0, "one");
        assert_eq!(
            snapshot.hook_descriptor(&first).unwrap(),
            *first.descriptor()
        );

        let mut hooks = root.hooks();
        let reader = hooks.reader().unwrap();
        let second = hooks
            .register_if("fixture", "prefix", "release:2", 1, Prefix("two"), Some(1))
            .unwrap();
        assert_eq!(root.revision().unwrap(), 2);
        assert_eq!(hooks.revision().unwrap(), 2);
        assert_eq!(root.event_types().revision().unwrap(), 1);
        assert_eq!(reader.revision().unwrap(), 2);
        assert_eq!(reader.list().unwrap().len(), 2);
        assert_eq!(reader.get(&first).unwrap().0, "one");
        assert_eq!(reader.get(&second).unwrap().0, "two");
        assert!(snapshot.hook(&second).is_err());
        assert!(hooks
            .register("fixture", "prefix", "release:2", 2, Prefix("duplicate"))
            .is_err());
        assert!(hooks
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
            assert!(hooks
                .register("fixture", "prefix", revision, 1, Prefix("invalid"))
                .is_err());
        }
        assert!(hooks
            .register(
                "fixture",
                "prefix",
                &"a".repeat(257),
                1,
                Prefix("oversized")
            )
            .is_err());
        assert!(hooks
            .register("fixture", "prefix", "release:3", 0, Prefix("invalid"))
            .is_err());
        assert_eq!(root.revision().unwrap(), 2);

        // An ignored contribution error poisons the whole root stage. Retrying
        // identical metadata cannot make its abandoned native key usable.
        let mut abandoned = None;
        assert!(root
            .register("fixture", Some(2), |registration| {
                abandoned = Some(registration.hook("prefix", "release:3", 1, Prefix("lost"))?);
                let _ = registration.event_type::<u64>("invalid id", 1);
                Ok(())
            })
            .is_err());
        let third = hooks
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

        let foreign = HookRegistry::new();
        let foreign_key = foreign
            .register("fixture", "prefix", "release:1", 1, Prefix("foreign"))
            .unwrap();
        assert_eq!(foreign_key.descriptor(), first.descriptor());
        assert_ne!(foreign_key, first);
        assert!(snapshot.hook(&foreign_key).is_err());
        assert!(foreign.get(&first).is_err());

        // The final root CAS also fences a concurrent leaf publication, even
        // when both successors chose the exact same name and leaf revision.
        let concurrent = root.clone();
        let mut raced = None;
        assert!(root
            .register("fixture", Some(3), |registration| {
                raced = Some(registration.hook("prefix", "release:4", 1, Prefix("lost"))?);
                concurrent.hooks().register(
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
        assert_eq!(hooks.list().unwrap().len(), 4);
        assert!(reader.get(&raced.unwrap()).is_err());
        assert_eq!(reader.descriptor(&first).unwrap(), *first.descriptor());

        let live = snapshot.hook(&first).unwrap();
        let weak = Arc::downgrade(&live);
        assert!(hooks.remove(&first, Some(4)).is_err());
        drop(concurrent);
        drop(root);
        assert!(hooks.remove(&first, Some(4)).is_err());
        drop(reader);
        assert!(hooks.remove(&first, Some(4)).is_err());
        assert_eq!(snapshot.hook(&first).unwrap().0, "one");
        drop(snapshot);
        assert!(hooks.remove(&first, Some(4)).is_err());
        drop(live);
        assert!(hooks.remove(&first, Some(4)).is_err());
        drop(weak);
        assert!(hooks.remove(&first, Some(3)).is_err());
        assert_eq!(hooks.remove(&first, Some(4)).unwrap(), 5);
        assert!(hooks.get(&first).is_err());
        assert_eq!(hooks.get(&second).unwrap().0, "two");
    }
}
