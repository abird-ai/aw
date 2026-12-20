//! Typed custom Event definition registry.
//!
//! EventTypeRegistry owns definition/schema identity only. It owns no Event
//! instances, history, grants, subscriptions or delivery authority.

use crate::{
    extension_registry::{DefinitionSnapshot, ExtensionRegistry},
    registry::{self, StagedRegistry},
    ComponentVersion, Error, Result, SchemaRegistration,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{any::TypeId, collections::BTreeMap, marker::PhantomData, sync::Arc};

const MAX_EVENT_TYPES: usize = 1024;

pub trait EventPayload: Serialize + DeserializeOwned + Send + Sync + 'static {}
impl<T> EventPayload for T where T: Serialize + DeserializeOwned + Send + Sync + 'static {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventSchemaRef {
    pub extension: String,
    pub id: String,
    pub version: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventTypeDescriptor {
    pub extension: String,
    pub id: String,
    pub event: String,
    pub schema_version: u32,
    pub registration_revision: u64,
}

#[derive(Debug)]
pub struct EventKey<T> {
    entry: Arc<EventTypeEntry>,
    // Keep the scalar accessors const.
    schema_version: u32,
    registration_revision: u64,
    value: PhantomData<fn() -> T>,
}

impl<T> Clone for EventKey<T> {
    fn clone(&self) -> Self {
        Self {
            entry: self.entry.clone(),
            schema_version: self.schema_version,
            registration_revision: self.registration_revision,
            value: PhantomData,
        }
    }
}

impl<T> PartialEq for EventKey<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.entry, &other.entry)
    }
}
impl<T> Eq for EventKey<T> {}

impl<T> EventKey<T> {
    pub fn extension(&self) -> &str {
        &self.entry.descriptor.extension
    }

    pub fn id(&self) -> &str {
        &self.entry.descriptor.id
    }

    pub fn event(&self) -> &str {
        &self.entry.descriptor.event
    }

    pub const fn schema_version(&self) -> u32 {
        self.schema_version
    }

    /// Stable native implementation, if supplied at registration.
    pub fn component_version(&self) -> Option<&ComponentVersion> {
        self.entry.registration.component_version()
    }

    pub const fn registration_revision(&self) -> u64 {
        self.registration_revision
    }

    pub fn schema(&self) -> EventSchemaRef {
        EventSchemaRef {
            extension: self.extension().to_owned(),
            id: self.id().to_owned(),
            version: self.schema_version,
        }
    }
}

// Only immutable identity. Holding an Event key neither keeps a publisher
// alive nor pins a Process, callback or current registry snapshot.
#[derive(Debug)]
struct EventTypeEntry {
    descriptor: EventTypeDescriptor,
    type_id: TypeId,
    registration: SchemaRegistration,
}

#[derive(Clone, Default)]
pub(crate) struct EventTypeSnapshot {
    pub(crate) revision: u64,
    entries: BTreeMap<String, Arc<EventTypeEntry>>,
}

fn encode_extension_id(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'_' => out.push_str("__"),
            b'.' => out.push_str("_d"),
            _ => out.push(byte as char),
        }
    }
    out
}

/// Qualified custom Event token. Checks naming only, not registration or access.
pub fn wire_event(extension: &str, id: &str) -> Result<String> {
    registry::validate_extension_id(extension)?;
    registry::validate_local_id(id)?;
    let extension = encode_extension_id(extension);
    let event = format!("#{extension}_{id}");
    if event.len() > 64 {
        return Err(Error::Limit(
            "EventType qualified custom Event token exceeds 64 bytes",
        ));
    }
    Ok(event)
}

pub(crate) fn validate_snapshot(snapshot: &EventTypeSnapshot) -> Result<()> {
    if snapshot.entries.len() > MAX_EVENT_TYPES {
        return Err(Error::Limit("too many registered EventTypes"));
    }
    for (event, entry) in &snapshot.entries {
        let descriptor = &entry.descriptor;
        if event != &descriptor.event
            || descriptor.schema_version == 0
            || descriptor.registration_revision == 0
            || descriptor.registration_revision > snapshot.revision
            || *event != wire_event(&descriptor.extension, &descriptor.id)?
        {
            return Err(Error::Config("invalid EventType registry snapshot".into()));
        }
    }
    Ok(())
}

#[derive(Clone)]
pub struct EventTypeRegistry {
    owner: Arc<StagedRegistry<DefinitionSnapshot>>,
}

pub struct EventTypeRegistryReader {
    reader: crate::publication::Reader<DefinitionSnapshot>,
    fence: std::sync::Weak<crate::publication::Publisher<DefinitionSnapshot>>,
}

impl Default for EventTypeRegistry {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) fn register_in<T: EventPayload>(
    snapshot: &mut EventTypeSnapshot,
    extension: &str,
    id: &str,
    version: SchemaRegistration,
) -> Result<EventKey<T>> {
    let schema_version = version.schema_version();
    if schema_version == 0 {
        return Err(Error::Config(
            "EventType schema version must be positive".into(),
        ));
    }
    let event = wire_event(extension, id)?;
    if let Some(entry) = snapshot.entries.get(event.as_str()) {
        return Err(Error::Conflict(
            if entry.descriptor.extension == extension && entry.descriptor.id == id {
                "EventType is already registered"
            } else {
                "EventType wire event is already registered"
            },
        ));
    }
    if snapshot.entries.len() >= MAX_EVENT_TYPES {
        return Err(Error::Limit("too many registered EventTypes"));
    }
    let revision = snapshot
        .revision
        .checked_add(1)
        .ok_or(Error::Limit("EventType registry revision exhausted"))?;
    let entry = Arc::new(EventTypeEntry {
        descriptor: EventTypeDescriptor {
            extension: extension.to_owned(),
            id: id.to_owned(),
            event: event.clone(),
            schema_version,
            registration_revision: revision,
        },
        type_id: TypeId::of::<T>(),
        registration: version,
    });
    snapshot.entries.insert(event, entry.clone());
    snapshot.revision = revision;
    Ok(EventKey {
        entry,
        schema_version,
        registration_revision: revision,
        value: PhantomData,
    })
}

pub(crate) fn remove_in<T: EventPayload>(
    snapshot: &mut EventTypeSnapshot,
    key: &EventKey<T>,
) -> Result<()> {
    revalidate_snapshot(snapshot, key)?;
    snapshot.revision = snapshot
        .revision
        .checked_add(1)
        .ok_or(Error::Limit("EventType registry revision exhausted"))?;
    snapshot.entries.remove(key.event());
    Ok(())
}

impl EventTypeRegistry {
    pub fn new() -> Self {
        ExtensionRegistry::new().event_types()
    }

    pub(crate) fn from_owner(owner: Arc<StagedRegistry<DefinitionSnapshot>>) -> Self {
        Self { owner }
    }

    pub fn revision(&self) -> Result<u64> {
        Ok(self.owner.current()?.value.event_types.revision)
    }

    pub fn reader(&self) -> Result<EventTypeRegistryReader> {
        Ok(EventTypeRegistryReader {
            reader: self.owner.reader_factory().reader()?,
            fence: self.owner.commit_fence(),
        })
    }

    pub fn register<T: EventPayload>(
        &self,
        extension: &str,
        id: &str,
        version: impl Into<SchemaRegistration>,
    ) -> Result<EventKey<T>> {
        self.register_if(extension, id, version, None)
    }

    pub fn register_if<T: EventPayload>(
        &self,
        extension: &str,
        id: &str,
        version: impl Into<SchemaRegistration>,
        expected_revision: Option<u64>,
    ) -> Result<EventKey<T>> {
        let stage = self.owner.stage(
            None,
            |current, _| {
                if expected_revision
                    .is_some_and(|expected| expected != current.event_types.revision)
                {
                    return Err(Error::Conflict("stale EventType registry revision"));
                }
                let mut next = current.clone();
                let key = register_in(&mut next.event_types, extension, id, version.into())?;
                Ok((next, key))
            },
            |next| validate_snapshot(&next.event_types),
        )?;
        self.owner.publish(stage).map(|(_, key)| key)
    }

    pub fn remove<T: EventPayload>(
        &self,
        key: &EventKey<T>,
        expected_registry_revision: Option<u64>,
    ) -> Result<u64> {
        let stage = self.owner.stage(
            None,
            |current, _| {
                if expected_registry_revision
                    .is_some_and(|expected| expected != current.event_types.revision)
                {
                    return Err(Error::Conflict("stale EventType registry revision"));
                }
                let mut next = current.clone();
                remove_in(&mut next.event_types, key)?;
                let revision = next.event_types.revision;
                Ok((next, revision))
            },
            |next| validate_snapshot(&next.event_types),
        )?;
        self.owner.publish(stage).map(|(_, revision)| revision)
    }

    pub fn revalidate<T: EventPayload>(&self, key: &EventKey<T>) -> Result<EventTypeDescriptor> {
        let current = self.owner.current()?;
        revalidate_snapshot(&current.value.event_types, key).cloned()
    }

    pub fn list(&self) -> Result<Vec<EventTypeDescriptor>> {
        let current = self.owner.current()?;
        Ok(list_in(&current.value.event_types))
    }
}

impl EventTypeRegistryReader {
    pub fn revision(&self) -> Result<u64> {
        Ok(self.reader.snapshot()?.value.event_types.revision)
    }

    pub fn revalidate<T: EventPayload>(&self, key: &EventKey<T>) -> Result<EventTypeDescriptor> {
        self.project_registered(key, Clone::clone)
    }

    /// Check this exact registration without projecting an owned descriptor.
    pub fn check_registered<T: EventPayload>(&self, key: &EventKey<T>) -> Result<()> {
        self.project_registered(key, |_| ())
    }

    fn project_registered<T: EventPayload, R>(
        &self,
        key: &EventKey<T>,
        project: impl FnOnce(&EventTypeDescriptor) -> R,
    ) -> Result<R> {
        let snapshot = self.reader.snapshot()?;
        revalidate_snapshot(&snapshot.value.event_types, key).map(project)
    }

    /// Commit an already prepared Store publication while this exact registration is live.
    /// No wait for a competing publisher. Never encode a payload or reenter the registry here.
    pub fn try_while_registered<T: EventPayload, R>(
        &self,
        key: &EventKey<T>,
        commit: impl FnOnce() -> Result<R>,
    ) -> Result<R> {
        self.fence
            .upgrade()
            .ok_or(Error::Storage("EventType publisher closed"))?
            .try_with_latest(|current| {
                revalidate_snapshot(&current.value.event_types, key)?;
                commit()
            })
    }

    /// Decode already disclosed data. Check the exact key before and after native
    /// deserialization, without holding a registry snapshot across application code.
    pub fn decode<T: EventPayload>(
        &self,
        key: &EventKey<T>,
        schema: Option<&EventSchemaRef>,
        data: Option<&serde_json::Value>,
    ) -> Result<T> {
        self.decode_with(key, schema, || data.cloned())
    }

    /// Decode an owned, already disclosed payload under the same key checks.
    pub fn decode_owned<T: EventPayload>(
        &self,
        key: &EventKey<T>,
        schema: Option<&EventSchemaRef>,
        data: Option<serde_json::Value>,
    ) -> Result<T> {
        self.decode_with(key, schema, || data)
    }

    fn decode_with<T: EventPayload>(
        &self,
        key: &EventKey<T>,
        schema: Option<&EventSchemaRef>,
        data: impl FnOnce() -> Option<serde_json::Value>,
    ) -> Result<T> {
        self.check_registered(key)?;
        if !schema.is_some_and(|schema| {
            schema.extension == key.extension()
                && schema.id == key.id()
                && schema.version == key.schema_version()
        }) {
            return Err(Error::Denied(
                "Event does not carry this typed schema identity",
            ));
        }
        let data = data().ok_or(Error::Denied("typed Event has no payload"))?;
        let decoded = serde_json::from_value(data)
            .map_err(|_| Error::Denied("Event payload does not match registered Rust type"));
        self.check_registered(key)?;
        decoded
    }

    pub fn list(&self) -> Result<Vec<EventTypeDescriptor>> {
        let snapshot = self.reader.snapshot()?;
        Ok(list_in(&snapshot.value.event_types))
    }
}

fn list_in(snapshot: &EventTypeSnapshot) -> Vec<EventTypeDescriptor> {
    let mut descriptors: Vec<_> = snapshot
        .entries
        .values()
        .map(|entry| entry.descriptor.clone())
        .collect();
    // Listing is by definition identity, not the escaped wire token.
    descriptors.sort_unstable_by(|a, b| (&a.extension, &a.id).cmp(&(&b.extension, &b.id)));
    descriptors
}

pub(crate) fn revalidate_snapshot<'a, T: EventPayload>(
    snapshot: &'a EventTypeSnapshot,
    key: &EventKey<T>,
) -> Result<&'a EventTypeDescriptor> {
    let entry = snapshot
        .entries
        .get(key.event())
        .ok_or(Error::Denied("EventType handle is stale"))?;
    if entry.type_id != TypeId::of::<T>() || !Arc::ptr_eq(entry, &key.entry) {
        return Err(Error::Denied("EventType handle is stale"));
    }
    Ok(&entry.descriptor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Serialize, Deserialize, PartialEq)]
    struct DecisionAccepted {
        value: u64,
    }

    #[derive(Debug, Serialize, Deserialize)]
    struct Different {
        value: String,
    }

    #[test]
    fn one_leaf_publication_is_atomic_and_handles_are_registration_local() {
        assert_eq!(
            wire_event("histate", "decision_accepted").unwrap(),
            "#histate_decision_accepted"
        );
        assert_ne!(
            wire_event("hi_state", "decision").unwrap(),
            wire_event("hi", "state_decision").unwrap(),
            "ExtensionId/local-id qualification must remain collision-safe"
        );

        let registry = EventTypeRegistry::new();
        let initial = registry.revision().unwrap();
        let key = registry
            .register::<DecisionAccepted>("histate", "decision_accepted", 1)
            .unwrap();
        assert_eq!(registry.revision().unwrap(), initial + 1);
        assert_eq!(key.registration_revision(), initial + 1);
        assert_eq!(
            registry.revalidate(&key).unwrap().event,
            "#histate_decision_accepted"
        );

        let other = registry
            .register::<Different>("histate", "other", 3)
            .unwrap();
        let retained = other.clone();
        assert_eq!(other, retained);
        assert!(registry.revision().unwrap() > key.registration_revision());
        registry.revalidate(&key).unwrap();
        registry.revalidate(&other).unwrap();

        let before_invalid = registry.revision().unwrap();
        assert!(registry
            .register::<Different>("histate", "bad space", 1)
            .is_err());
        assert_eq!(registry.revision().unwrap(), before_invalid);
        assert_eq!(registry.list().unwrap().len(), 2);

        registry.remove(&other, Some(before_invalid)).unwrap();
        assert!(registry.revalidate(&other).is_err());
        registry.revalidate(&key).unwrap();

        let replacement = registry
            .register::<Different>("histate", "other", 3)
            .unwrap();
        assert!(replacement.registration_revision() > other.registration_revision());
        assert_eq!(replacement.schema(), retained.schema());
        assert!(registry.revalidate(&retained).is_err());
        registry.revalidate(&replacement).unwrap();
        let reader = registry.reader().unwrap();
        assert!(matches!(
            reader.check_registered(&retained),
            Err(Error::Denied("EventType handle is stale"))
        ));
        reader.check_registered(&replacement).unwrap();
        drop(registry);
        assert!(matches!(
            reader.try_while_registered(&replacement, || -> Result<()> {
                panic!("closed publisher")
            }),
            Err(Error::Storage("EventType publisher closed"))
        ));
    }

    #[test]
    fn wire_index_keeps_distinct_identity_order_and_rejects_aliases() {
        let registry = EventTypeRegistry::new();
        let dotted = registry.register::<u64>("meter.live", "temp", 1).unwrap();
        let plain = registry.register::<u64>("meter", "temp", 1).unwrap();
        assert!(dotted.event() < plain.event());
        assert_eq!(
            registry
                .list()
                .unwrap()
                .into_iter()
                .map(|entry| entry.extension)
                .collect::<Vec<_>>(),
            ["meter", "meter.live"]
        );

        let revision = registry.revision().unwrap();
        assert_eq!(wire_event("meter", "dlive_temp").unwrap(), dotted.event());
        assert!(matches!(
            registry.register::<u64>("meter", "dlive_temp", 1),
            Err(Error::Conflict(
                "EventType wire event is already registered"
            ))
        ));
        assert!(matches!(
            registry.register::<u64>("meter.live", "temp", 2),
            Err(Error::Conflict("EventType is already registered"))
        ));
        assert_eq!(registry.revision().unwrap(), revision);
        registry.revalidate(&dotted).unwrap();
        registry.revalidate(&plain).unwrap();

        registry.remove(&dotted, Some(revision)).unwrap();
        let alias = registry.register::<u64>("meter", "dlive_temp", 1).unwrap();
        assert_eq!(alias.event(), dotted.event());
        assert!(registry.revalidate(&dotted).is_err());
        registry.revalidate(&alias).unwrap();
        registry.revalidate(&plain).unwrap();
    }
}
