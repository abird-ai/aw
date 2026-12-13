//! Typed durable EventHandler definition registry.
//!
//! Definitions are inert. Store activation owns service authority, baseline,
//! retention and receipts; this leaf owns only stable definition identity and
//! concrete native implementation type.

use crate::{
    extension_registry::{DefinitionSnapshot, ExtensionRegistry},
    publication,
    registry::{self, StagedRegistry},
    ComponentVersion, Error, Result, SchemaRegistration,
};
use serde::{Deserialize, Serialize};
use std::{
    any::{Any, TypeId},
    collections::BTreeMap,
    marker::PhantomData,
    sync::Arc,
};

const MAX_EVENT_HANDLERS: usize = 1024;
const MAX_EVENT_PATTERN_BYTES: usize = 2048;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventHandlerDescriptor {
    pub extension: String,
    pub id: String,
    pub pattern: String,
    pub schema_version: u32,
    pub registration_revision: u64,
}

#[derive(Debug)]
pub struct EventHandlerKey<H> {
    extension: String,
    id: String,
    pattern: String,
    schema_version: u32,
    registration_revision: u64,
    identity: Arc<Option<ComponentVersion>>,
    implementation: PhantomData<fn() -> H>,
}

impl<H> Clone for EventHandlerKey<H> {
    fn clone(&self) -> Self {
        Self {
            extension: self.extension.clone(),
            id: self.id.clone(),
            pattern: self.pattern.clone(),
            schema_version: self.schema_version,
            registration_revision: self.registration_revision,
            identity: self.identity.clone(),
            implementation: PhantomData,
        }
    }
}

impl<H> PartialEq for EventHandlerKey<H> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.identity, &other.identity)
            && self.extension == other.extension
            && self.id == other.id
            && self.pattern == other.pattern
            && self.schema_version == other.schema_version
            && self.registration_revision == other.registration_revision
    }
}
impl<H> Eq for EventHandlerKey<H> {}

impl<H> EventHandlerKey<H> {
    pub fn extension(&self) -> &str {
        &self.extension
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    pub const fn schema_version(&self) -> u32 {
        self.schema_version
    }

    /// Stable native implementation, if supplied at registration.
    pub fn component_version(&self) -> Option<&ComponentVersion> {
        self.identity.as_ref().as_ref()
    }

    pub const fn registration_revision(&self) -> u64 {
        self.registration_revision
    }

    pub fn descriptor(&self) -> EventHandlerDescriptor {
        EventHandlerDescriptor {
            extension: self.extension.clone(),
            id: self.id.clone(),
            pattern: self.pattern.clone(),
            schema_version: self.schema_version,
            registration_revision: self.registration_revision,
        }
    }
}

#[derive(Clone)]
struct EventHandlerEntry {
    descriptor: EventHandlerDescriptor,
    type_id: TypeId,
    identity: Arc<Option<ComponentVersion>>,
    implementation: Arc<dyn Any + Send + Sync>,
}

#[derive(Clone, Default)]
pub(crate) struct EventHandlerSnapshot {
    pub(crate) revision: u64,
    entries: BTreeMap<(String, String), EventHandlerEntry>,
}

fn validate_pattern(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > MAX_EVENT_PATTERN_BYTES
        || !value.is_ascii()
        || value.chars().any(char::is_control)
    {
        return Err(Error::Config(
            "EventHandler pattern must be bounded printable ASCII".into(),
        ));
    }
    Ok(())
}

pub(crate) fn validate_snapshot(snapshot: &EventHandlerSnapshot) -> Result<()> {
    if snapshot.entries.len() > MAX_EVENT_HANDLERS {
        return Err(Error::Limit("too many registered EventHandlers"));
    }
    for ((extension, id), entry) in &snapshot.entries {
        if &entry.descriptor.extension != extension
            || &entry.descriptor.id != id
            || entry.descriptor.schema_version == 0
            || entry.descriptor.registration_revision == 0
            || entry.descriptor.registration_revision > snapshot.revision
        {
            return Err(Error::Config(
                "invalid EventHandler registry snapshot".into(),
            ));
        }
        registry::validate_extension_id(extension)?;
        registry::validate_local_id(id)?;
        validate_pattern(&entry.descriptor.pattern)?;
    }
    Ok(())
}

fn require_revision(snapshot: &EventHandlerSnapshot, expected: Option<u64>) -> Result<()> {
    if expected.is_some_and(|revision| revision != snapshot.revision) {
        return Err(Error::Conflict("stale registry revision"));
    }
    Ok(())
}

fn next_revision(snapshot: &EventHandlerSnapshot) -> Result<u64> {
    snapshot
        .revision
        .checked_add(1)
        .ok_or(Error::Limit("EventHandler registry revision exhausted"))
}

/// Build one definition in a private candidate. A returned key is usable only
/// if the exact candidate entry is eventually published by its original owner.
pub(crate) fn register_in<H: Send + Sync + 'static>(
    snapshot: &mut EventHandlerSnapshot,
    extension: &str,
    id: &str,
    pattern: &str,
    version: SchemaRegistration,
    handler: H,
) -> Result<EventHandlerKey<H>> {
    let schema = version.schema_version();
    let component = match version {
        SchemaRegistration::SchemaOnly(_) => None,
        SchemaRegistration::Pinned(component) => Some(component),
    };
    register_with_schema_in(snapshot, extension, id, pattern, schema, component, handler)
}

pub(crate) fn register_with_schema_in<H: Send + Sync + 'static>(
    snapshot: &mut EventHandlerSnapshot,
    extension: &str,
    id: &str,
    pattern: &str,
    schema_version: u32,
    component: Option<ComponentVersion>,
    handler: H,
) -> Result<EventHandlerKey<H>> {
    registry::validate_extension_id(extension)?;
    registry::validate_local_id(id)?;
    validate_pattern(pattern)?;
    if schema_version == 0 {
        return Err(Error::Config(
            "EventHandler schema version must be positive".into(),
        ));
    }
    let extension = extension.to_owned();
    let id = id.to_owned();
    let pattern = pattern.to_owned();
    if snapshot
        .entries
        .contains_key(&(extension.clone(), id.clone()))
    {
        return Err(Error::Conflict("EventHandler is already registered"));
    }
    if snapshot.entries.len() >= MAX_EVENT_HANDLERS {
        return Err(Error::Limit("too many registered EventHandlers"));
    }
    let revision = next_revision(snapshot)?;
    let identity = Arc::new(component);
    let key = EventHandlerKey {
        extension,
        id,
        pattern,
        schema_version,
        registration_revision: revision,
        identity: identity.clone(),
        implementation: PhantomData,
    };
    snapshot.entries.insert(
        (key.extension.clone(), key.id.clone()),
        EventHandlerEntry {
            descriptor: key.descriptor(),
            type_id: TypeId::of::<H>(),
            identity,
            implementation: Arc::new(handler),
        },
    );
    snapshot.revision = revision;
    Ok(key)
}

pub(crate) fn descriptor_in<H: Send + Sync + 'static>(
    snapshot: &EventHandlerSnapshot,
    key: &EventHandlerKey<H>,
) -> Result<EventHandlerDescriptor> {
    Ok(revalidate_snapshot(snapshot, key)?.descriptor.clone())
}

pub(crate) fn get_in<H: Send + Sync + 'static>(
    snapshot: &EventHandlerSnapshot,
    key: &EventHandlerKey<H>,
) -> Result<Arc<H>> {
    revalidate_snapshot(snapshot, key)?
        .implementation
        .clone()
        .downcast::<H>()
        .map_err(|_| Error::Denied("EventHandler implementation type changed"))
}

pub(crate) fn list_in(snapshot: &EventHandlerSnapshot) -> Vec<EventHandlerDescriptor> {
    snapshot
        .entries
        .values()
        .map(|entry| entry.descriptor.clone())
        .collect()
}

#[derive(Clone)]
pub struct EventHandlerRegistry {
    owner: Arc<StagedRegistry<DefinitionSnapshot>>,
}

pub struct EventHandlerRegistryReader {
    reader: publication::Reader<DefinitionSnapshot>,
    fence: std::sync::Weak<publication::Publisher<DefinitionSnapshot>>,
}

impl Default for EventHandlerRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl EventHandlerRegistry {
    pub fn new() -> Self {
        ExtensionRegistry::new().event_handlers()
    }

    pub(crate) fn from_owner(owner: Arc<StagedRegistry<DefinitionSnapshot>>) -> Self {
        Self { owner }
    }

    pub fn revision(&self) -> Result<u64> {
        Ok(self.owner.current()?.value.event_handlers.revision)
    }

    pub fn reader(&self) -> Result<EventHandlerRegistryReader> {
        Ok(EventHandlerRegistryReader {
            reader: self.owner.reader_factory().reader()?,
            fence: self.owner.commit_fence(),
        })
    }

    pub fn register<H: Send + Sync + 'static>(
        &self,
        extension: &str,
        id: &str,
        pattern: &str,
        version: impl Into<SchemaRegistration>,
        handler: H,
    ) -> Result<EventHandlerKey<H>> {
        self.register_if(extension, id, pattern, version, handler, None)
    }

    pub fn register_if<H: Send + Sync + 'static>(
        &self,
        extension: &str,
        id: &str,
        pattern: &str,
        version: impl Into<SchemaRegistration>,
        handler: H,
        expected_revision: Option<u64>,
    ) -> Result<EventHandlerKey<H>> {
        let stage = self.owner.stage(
            None,
            |current, _| {
                require_revision(&current.event_handlers, expected_revision)?;
                let mut next = current.clone();
                let key = register_in(
                    &mut next.event_handlers,
                    extension,
                    id,
                    pattern,
                    version.into(),
                    handler,
                )?;
                Ok((next, key))
            },
            |next| validate_snapshot(&next.event_handlers),
        )?;
        self.owner.publish(stage).map(|(_, key)| key)
    }

    pub fn remove<H: Send + Sync + 'static>(
        &self,
        key: &EventHandlerKey<H>,
        expected_registry_revision: Option<u64>,
    ) -> Result<u64> {
        let stage = self.owner.stage(
            None,
            |current, _| {
                require_revision(&current.event_handlers, expected_registry_revision)?;
                revalidate_snapshot(&current.event_handlers, key)?;
                let revision = next_revision(&current.event_handlers)?;
                let mut next = current.clone();
                next.event_handlers
                    .entries
                    .remove(&(key.extension.clone(), key.id.clone()));
                next.event_handlers.revision = revision;
                Ok((next, revision))
            },
            |next| validate_snapshot(&next.event_handlers),
        )?;
        self.owner.publish(stage).map(|(_, revision)| revision)
    }

    pub fn list(&self) -> Result<Vec<EventHandlerDescriptor>> {
        let current = self.owner.current()?;
        Ok(list_in(&current.value.event_handlers))
    }
}

impl EventHandlerRegistryReader {
    pub fn revision(&self) -> Result<u64> {
        Ok(self.reader.snapshot()?.value.event_handlers.revision)
    }

    pub fn descriptor<H: Send + Sync + 'static>(
        &self,
        key: &EventHandlerKey<H>,
    ) -> Result<EventHandlerDescriptor> {
        let snapshot = self.reader.snapshot()?;
        descriptor_in(&snapshot.value.event_handlers, key)
    }

    /// Commit a prepared executor attachment against this exact registration.
    /// Do not wait, reenter the registry or invoke a Handler under the fence.
    pub fn try_while_registered<H: Send + Sync + 'static, R>(
        &self,
        key: &EventHandlerKey<H>,
        commit: impl FnOnce() -> Result<R>,
    ) -> Result<R> {
        self.fence
            .upgrade()
            .ok_or(Error::Storage("EventHandler publisher closed"))?
            .try_with_latest(|current| {
                revalidate_snapshot(&current.value.event_handlers, key)?;
                commit()
            })
    }

    pub fn get<H: Send + Sync + 'static>(&self, key: &EventHandlerKey<H>) -> Result<Arc<H>> {
        let snapshot = self.reader.snapshot()?;
        get_in(&snapshot.value.event_handlers, key)
    }

    pub fn list(&self) -> Result<Vec<EventHandlerDescriptor>> {
        let snapshot = self.reader.snapshot()?;
        Ok(list_in(&snapshot.value.event_handlers))
    }
}

fn revalidate_snapshot<'a, H: Send + Sync + 'static>(
    snapshot: &'a EventHandlerSnapshot,
    key: &EventHandlerKey<H>,
) -> Result<&'a EventHandlerEntry> {
    let entry = snapshot
        .entries
        .get(&(key.extension.clone(), key.id.clone()))
        .ok_or(Error::Denied("EventHandler handle is stale"))?;
    if !Arc::ptr_eq(&entry.identity, &key.identity)
        || entry.type_id != TypeId::of::<H>()
        || entry.descriptor.pattern != key.pattern
        || entry.descriptor.schema_version != key.schema_version
        || entry.descriptor.registration_revision != key.registration_revision
    {
        return Err(Error::Denied("EventHandler handle is stale"));
    }
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Eq)]
    struct Indexer(u64);

    #[derive(Debug)]
    struct Replacement;

    #[test]
    fn handler_leaf_reuses_staged_registry_and_pins_exact_registration() {
        let registry = EventHandlerRegistry::new();
        let initial = registry.revision().unwrap();
        let key = registry
            .register(
                "histate",
                "decision_indexer",
                "d:acme.i:alice.p:core.a:*.e:#histate_decision_accepted",
                1,
                Indexer(7),
            )
            .unwrap();
        assert_eq!(key.registration_revision(), initial + 1);

        let reader = registry.reader().unwrap();
        assert_eq!(reader.get(&key).unwrap().as_ref(), &Indexer(7));
        let foreign = EventHandlerRegistry::new();
        let foreign_key = foreign
            .register(
                key.extension(),
                key.id(),
                key.pattern(),
                key.schema_version(),
                Indexer(8),
            )
            .unwrap();
        assert_eq!(foreign_key.descriptor(), key.descriptor());
        assert_ne!(foreign_key, key);
        assert!(reader.get(&foreign_key).is_err());
        assert!(foreign.reader().unwrap().get(&key).is_err());
        assert!(foreign.remove(&key, None).is_err());
        assert_eq!(reader.get(&key.clone()).unwrap().as_ref(), &Indexer(7));

        let other = registry
            .register(
                "histate",
                "other",
                "d:acme.i:alice.p:core.a:*.e:#other",
                1,
                Replacement,
            )
            .unwrap();
        reader.descriptor(&key).unwrap();
        registry.remove(&other, None).unwrap();
        reader.descriptor(&key).unwrap();

        let before_invalid = registry.revision().unwrap();
        assert!(registry
            .register(
                "histate",
                "bad space",
                "not a control
pattern",
                1,
                Replacement
            )
            .is_err());
        assert_eq!(registry.revision().unwrap(), before_invalid);

        // An unpublished candidate can return a handle to its caller. Reusing
        // its exact descriptor and local revision must not publish that handle.
        let mut abandoned = registry
            .owner
            .current()
            .unwrap()
            .value
            .event_handlers
            .clone();
        let leaked = register_in(
            &mut abandoned,
            "histate",
            "abandoned",
            "d:acme.>",
            1.into(),
            Indexer(9),
        )
        .unwrap();
        assert!(reader.get(&leaked).is_err());
        let published = registry
            .register("histate", "abandoned", "d:acme.>", 1, Indexer(10))
            .unwrap();
        assert_eq!(published.descriptor(), leaked.descriptor());
        assert_ne!(published, leaked);
        assert!(reader.get(&leaked).is_err());
        assert!(registry.remove(&leaked, None).is_err());
        assert_eq!(reader.get(&published).unwrap().as_ref(), &Indexer(10));

        registry.remove(&key, None).unwrap();
        assert!(reader.descriptor(&key).is_err());
        let replacement = registry
            .register(
                "histate",
                "decision_indexer",
                "d:acme.i:alice.p:core.a:*.e:#histate_decision_accepted",
                1,
                Replacement,
            )
            .unwrap();
        assert!(replacement.registration_revision() > key.registration_revision());
        assert!(reader.descriptor(&key).is_err());
    }
}
