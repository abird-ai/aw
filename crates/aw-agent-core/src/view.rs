//! Typed pull/read definitions. A View receives an already-authorized
//! host projection, never a resource locator with implicit read authority.
//! Native callers retain typed queries/results; codecs are opt-in at the wire.
use crate::{
    extension_registry::{DefinitionSnapshot, ExtensionRegistry, ExtensionRegistrySnapshot},
    publication,
    registry::{self, NativeDefinition, StagedRegistry},
    ComponentVersion, Error, Result, SchemaRegistration,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::{any::Any, collections::BTreeMap, marker::PhantomData, sync::Arc};

pub const MAX_VIEW_NAMES: usize = 16;
pub const MAX_VIEW_NAME_BYTES: usize = 97;
pub const MAX_VIEW_RESULT_BYTES: usize = 32 * 1024;

/// Bounded public errors: never serialize provider/host diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewFailure {
    Unknown,
    Denied,
    Unavailable,
    StaleSchema,
    ExecutionFailed,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ViewOutcome {
    Ok { value: Value },
    Error { code: ViewFailure },
}

impl From<ViewFailure> for ViewOutcome {
    fn from(code: ViewFailure) -> Self {
        Self::Error { code }
    }
}

/// Trusted native code; neither registration nor invocation grants authority.
/// This read-only leaf is for host presentation, NOT model/durable admission.
/// Such admission additionally needs the originating disclosure manifest.
pub trait View: Send + Sync + 'static {
    type Resource: Send + Sync + 'static;
    type Query: Send + Sync + 'static;
    type Output: Send + Sync + 'static;
    fn read(
        &self,
        resource: &Self::Resource,
        query: Self::Query,
    ) -> std::result::Result<Self::Output, ViewFailure>;
}

/// Typed pull without blocking a host thread. Native synchronous Views
/// already satisfy this contract. Async-only facets have no sync wire reader.
pub trait AsyncView: Send + Sync + 'static {
    type Resource: Send + Sync + 'static;
    type Query: Send + Sync + 'static;
    type Output: Send + Sync + 'static;
    fn read_async(
        &self,
        resource: &Self::Resource,
        query: Self::Query,
    ) -> impl std::future::Future<Output = std::result::Result<Self::Output, ViewFailure>> + Send;
}

impl<V: View> AsyncView for V {
    type Resource = V::Resource;
    type Query = V::Query;
    type Output = V::Output;

    async fn read_async(
        &self,
        resource: &Self::Resource,
        query: Self::Query,
    ) -> std::result::Result<Self::Output, ViewFailure> {
        self.read(resource, query)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewDescriptor {
    pub name: String,
    pub schema_version: u32,
    pub registration_revision: u64,
    pub wire: bool,
}

pub struct ViewHandle<V> {
    descriptor: ViewDescriptor,
    identity: Arc<()>,
    registration: Arc<SchemaRegistration>,
    view: PhantomData<fn() -> V>,
}

impl<V> Clone for ViewHandle<V> {
    fn clone(&self) -> Self {
        Self {
            descriptor: self.descriptor.clone(),
            identity: self.identity.clone(),
            registration: self.registration.clone(),
            view: PhantomData,
        }
    }
}

impl<V> ViewHandle<V> {
    /// Stable native implementation, if supplied at registration.
    pub fn component_version(&self) -> Option<&ComponentVersion> {
        self.registration.component_version()
    }

    pub(crate) fn extension(&self) -> &str {
        // Extension IDs can contain dots; local View IDs cannot.
        self.descriptor
            .name
            .rsplit_once('.')
            .map_or("", |(extension, _)| extension)
    }

    pub fn descriptor(&self) -> &ViewDescriptor {
        &self.descriptor
    }
}

/// Same bounded name grammar for native and transport include requests.
pub fn validate_included_names(names: &[&str]) -> Result<()> {
    if names.len() > MAX_VIEW_NAMES {
        return Err(Error::Limit("too many included Views"));
    }
    for (index, &name) in names.iter().enumerate() {
        if name.is_empty()
            || name.len() > MAX_VIEW_NAME_BYTES
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return Err(Error::Protocol("invalid included View name"));
        }
        if names[..index].contains(&name) {
            return Err(Error::Protocol("duplicate included View"));
        }
    }
    Ok(())
}

pub(crate) fn selected<'a, T>(
    approved: &'a [T],
    name: &str,
    name_of: impl Fn(&T) -> &str,
) -> std::result::Result<&'a T, ViewFailure> {
    if approved.len() > MAX_VIEW_NAMES {
        return Err(ViewFailure::Denied);
    }
    let mut matches = approved.iter().filter(|key| name_of(key) == name);
    let key = matches.next().ok_or(ViewFailure::Unknown)?;
    if matches.next().is_some() {
        return Err(ViewFailure::Denied);
    }
    Ok(key)
}

fn isolated<T>(
    read: impl FnOnce() -> std::result::Result<T, ViewFailure>,
) -> std::result::Result<T, ViewFailure> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(read))
        .unwrap_or(Err(ViewFailure::ExecutionFailed))
}

type TextView<R> = dyn View<Resource = R, Query = (), Output = String>;

// Erase only the implementation type. A name or descriptor cannot stand in for a handle.
trait TextKey<R>: Sync {
    fn name(&self) -> &str;
    fn resolve(&self, snapshot: &ExtensionRegistrySnapshot) -> Result<Arc<TextView<R>>>;
}

impl<R, V: View<Resource = R, Query = (), Output = String>> TextKey<R> for ViewHandle<V> {
    fn name(&self) -> &str {
        &self.descriptor.name
    }

    fn resolve(&self, snapshot: &ExtensionRegistrySnapshot) -> Result<Arc<TextView<R>>> {
        Ok(snapshot.view(self)?)
    }
}

/// One native presentation read. Names request facets; only the trusted Host
/// may approve exact handles to receive this particular resource.
pub struct TextViews<'a, R> {
    registry: &'a ExtensionRegistry,
    names: &'a [&'a str],
    approved: Vec<&'a dyn TextKey<R>>,
}

/// An authorized core read with one typed presentation result.
#[derive(Debug, PartialEq, Eq)]
pub struct WithView<R, O> {
    pub core: R,
    pub view: std::result::Result<O, ViewFailure>,
}

/// Native text, not a transport envelope or a disclosure manifest.
#[derive(Debug, PartialEq, Eq)]
pub struct WithViews<R> {
    pub core: R,
    pub extensions: BTreeMap<String, std::result::Result<Box<str>, ViewFailure>>,
}

impl<'a, R: Send + Sync + 'static> TextViews<'a, R> {
    pub fn new(registry: &'a ExtensionRegistry, names: &'a [&'a str]) -> Result<Self> {
        validate_included_names(names)?;
        Ok(Self {
            registry,
            names,
            approved: Vec::new(),
        })
    }

    /// Limit the disclosure selection independently of the requested names.
    pub fn approve<V: View<Resource = R, Query = (), Output = String>>(
        &mut self,
        key: &'a ViewHandle<V>,
    ) -> Result<()> {
        if self.approved.len() >= MAX_VIEW_NAMES {
            return Err(Error::Limit("too many approved Views"));
        }
        self.approved.push(key);
        Ok(())
    }

    /// Consume one selection **after** core authorization. Pin only requested
    /// implementations from one root before callbacks. Only the outer request
    /// window can withhold the snapshot, never a View or a registry failure.
    pub fn read(self, core: R, check: impl Fn() -> Result<()>) -> Result<WithViews<R>> {
        self.read_from(core, |resource| Some(resource), check)
    }

    /// Borrow just the approved projection of an authorized reply. If there
    /// is no resource (e.g. an unchanged comparison), return the original
    /// reply without resolving names or invoking any View.
    pub fn read_from<T>(
        self,
        core: T,
        resource: impl FnOnce(&T) -> Option<&R>,
        check: impl Fn() -> Result<()>,
    ) -> Result<WithViews<T>> {
        self.read_from_guarded(core, resource, |_| check())
    }

    /// Check the original reply before each authorized callback and before
    /// returning it. The host can recheck disclosure without rebuilding it.
    pub fn read_from_guarded<T>(
        self,
        core: T,
        resource: impl FnOnce(&T) -> Option<&R>,
        check: impl Fn(&T) -> Result<()>,
    ) -> Result<WithViews<T>> {
        let mut extensions = BTreeMap::new();
        let Some(resource) = resource(&core) else {
            check(&core)?;
            return Ok(WithViews { core, extensions });
        };
        let mut pending = Vec::new();
        if !self.names.is_empty() {
            let snapshot = self.registry.snapshot().ok();
            for &name in self.names {
                let resolved = selected(&self.approved, name, |key| key.name()).and_then(|key| {
                    key.resolve(snapshot.as_ref().ok_or(ViewFailure::Unavailable)?)
                        .map_err(|_| ViewFailure::Unavailable)
                });
                match resolved {
                    Ok(view) => pending.push((name, view)),
                    Err(code) => {
                        extensions.insert(name.to_owned(), Err(code));
                    }
                }
            }
        }
        for (name, view) in pending {
            check(&core)?;
            let value = isolated(|| {
                let text = view.read(resource, ())?;
                if text.len() > MAX_VIEW_RESULT_BYTES {
                    return Err(ViewFailure::ExecutionFailed);
                }
                Ok(text.into_boxed_str())
            });
            extensions.insert(name.to_owned(), value);
        }
        check(&core)?;
        Ok(WithViews { core, extensions })
    }
}

type WireRead =
    fn(&NativeDefinition, &dyn Any, Value, usize) -> std::result::Result<Value, ViewFailure>;

#[derive(Clone)]
pub(crate) struct Entry {
    descriptor: ViewDescriptor,
    registration: Arc<SchemaRegistration>,
    implementation: NativeDefinition,
    wire: Option<WireRead>,
}

#[derive(Clone, Default)]
pub(crate) struct ViewSnapshot {
    pub(crate) revision: u64,
    pub(crate) entries: BTreeMap<String, Entry>,
}

#[derive(Clone)]
pub struct ViewRegistry {
    owner: Arc<StagedRegistry<DefinitionSnapshot>>,
    identity: Arc<()>,
}

pub struct ViewRegistryReader {
    reader: publication::Reader<DefinitionSnapshot>,
    identity: Arc<()>,
    _owner: std::sync::Weak<StagedRegistry<DefinitionSnapshot>>,
}

impl Default for ViewRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ViewRegistry {
    pub fn new() -> Self {
        ExtensionRegistry::new().views()
    }

    pub(crate) fn from_owner(
        owner: Arc<StagedRegistry<DefinitionSnapshot>>,
        identity: Arc<()>,
    ) -> Self {
        Self { owner, identity }
    }

    pub fn revision(&self) -> Result<u64> {
        Ok(self.owner.current()?.value.views.revision)
    }

    pub fn reader(&self) -> Result<ViewRegistryReader> {
        Ok(ViewRegistryReader {
            reader: self.owner.reader_factory().reader()?,
            identity: self.identity.clone(),
            _owner: Arc::downgrade(&self.owner),
        })
    }

    pub fn register<V: AsyncView>(
        &self,
        extension: &str,
        id: &str,
        version: impl Into<SchemaRegistration>,
        view: V,
        expected_revision: Option<u64>,
    ) -> Result<ViewHandle<V>> {
        self.register_in(extension, id, version.into(), view, None, expected_revision)
    }

    pub fn register_wire<V: View>(
        &self,
        extension: &str,
        id: &str,
        version: impl Into<SchemaRegistration>,
        view: V,
        expected_revision: Option<u64>,
    ) -> Result<ViewHandle<V>>
    where
        V::Query: DeserializeOwned,
        V::Output: Serialize,
    {
        self.register_in(
            extension,
            id,
            version.into(),
            view,
            Some(wire_read::<V>),
            expected_revision,
        )
    }

    fn register_in<V: AsyncView>(
        &self,
        extension: &str,
        id: &str,
        version: SchemaRegistration,
        view: V,
        wire: Option<WireRead>,
        expected_revision: Option<u64>,
    ) -> Result<ViewHandle<V>> {
        let stage = self.owner.stage(
            None,
            |current, _| {
                require_revision(&current.views, expected_revision)?;
                let mut next = current.clone();
                let handle = insert_in(
                    &mut next.views,
                    extension,
                    id,
                    version,
                    view,
                    wire,
                    &self.identity,
                )?;
                Ok((next, handle))
            },
            |next| validate_snapshot(&next.views),
        )?;
        self.owner.publish(stage).map(|(_, handle)| handle)
    }

    pub fn list(&self) -> Result<Vec<ViewDescriptor>> {
        Ok(list_in(&self.owner.current()?.value.views))
    }

    /// Quiescent definition withdrawal. A shared root also requires its sibling
    /// facades and coherent snapshots to release custody. No authority changes.
    pub fn remove<V: AsyncView>(
        &mut self,
        handle: &ViewHandle<V>,
        expected_revision: Option<u64>,
    ) -> Result<u64> {
        withdraw(
            &mut self.owner,
            &self.identity,
            handle,
            None,
            expected_revision,
        )
        .map(|(_, revision)| revision)
    }
}

pub(crate) fn require_idle_in<V: AsyncView>(
    snapshot: &ViewSnapshot,
    identity: &Arc<()>,
    handle: &ViewHandle<V>,
) -> Result<()> {
    let entry = entry_in(snapshot, identity, handle)?;
    drop(entry.implementation.get::<V>()?);
    entry.implementation.require_idle()
}

pub(crate) fn remove_in<V: AsyncView>(
    snapshot: &mut ViewSnapshot,
    identity: &Arc<()>,
    handle: &ViewHandle<V>,
) -> Result<()> {
    require_idle_in(snapshot, identity, handle)?;
    snapshot.revision = next_revision(snapshot)?;
    snapshot.entries.remove(&handle.descriptor.name);
    Ok(())
}

pub(crate) fn withdraw<V: AsyncView>(
    owner: &mut Arc<StagedRegistry<DefinitionSnapshot>>,
    identity: &Arc<()>,
    handle: &ViewHandle<V>,
    expected_root: Option<u64>,
    expected_view: Option<u64>,
) -> Result<(u64, u64)> {
    if !Arc::ptr_eq(identity, &handle.identity) {
        return Err(Error::Denied("View belongs to another registry"));
    }
    let owner =
        Arc::get_mut(owner).ok_or(Error::Conflict("View registry has live owners or readers"))?;
    let stage = owner.stage(
        expected_root,
        |current, _| {
            require_revision(&current.views, expected_view)?;
            let mut next = current.clone();
            remove_in(&mut next.views, identity, handle)?;
            let revision = next.views.revision;
            Ok((next, revision))
        },
        |next| validate_snapshot(&next.views),
    )?;
    owner.withdraw(stage)
}

fn require_revision(snapshot: &ViewSnapshot, expected: Option<u64>) -> Result<()> {
    if expected.is_some_and(|value| value != snapshot.revision) {
        return Err(Error::Conflict("stale View registry revision"));
    }
    Ok(())
}

fn next_revision(snapshot: &ViewSnapshot) -> Result<u64> {
    snapshot
        .revision
        .checked_add(1)
        .ok_or(Error::Limit("View registry revision exhausted"))
}

pub(crate) fn validate_snapshot(snapshot: &ViewSnapshot) -> Result<()> {
    if snapshot.entries.len() > 1024 {
        return Err(Error::Limit("too many registered Views"));
    }
    for (name, entry) in &snapshot.entries {
        if name != &entry.descriptor.name
            || entry.descriptor.schema_version == 0
            || entry.descriptor.registration_revision == 0
            || entry.descriptor.registration_revision > snapshot.revision
            || entry.descriptor.wire != entry.wire.is_some()
        {
            return Err(Error::Config("invalid View registry snapshot".into()));
        }
    }
    Ok(())
}

pub(crate) fn register_native_in<V: AsyncView>(
    snapshot: &mut ViewSnapshot,
    extension: &str,
    id: &str,
    version: SchemaRegistration,
    view: V,
    identity: &Arc<()>,
) -> Result<ViewHandle<V>> {
    insert_in(snapshot, extension, id, version, view, None, identity)
}

pub(crate) fn register_wire_in<V: View>(
    snapshot: &mut ViewSnapshot,
    extension: &str,
    id: &str,
    version: SchemaRegistration,
    view: V,
    identity: &Arc<()>,
) -> Result<ViewHandle<V>>
where
    V::Query: DeserializeOwned,
    V::Output: Serialize,
{
    insert_in(
        snapshot,
        extension,
        id,
        version,
        view,
        Some(wire_read::<V>),
        identity,
    )
}

fn insert_in<V: AsyncView>(
    snapshot: &mut ViewSnapshot,
    extension: &str,
    id: &str,
    version: SchemaRegistration,
    view: V,
    wire: Option<WireRead>,
    identity: &Arc<()>,
) -> Result<ViewHandle<V>> {
    registry::validate_extension_id(extension)?;
    registry::validate_local_id(id)?;
    let schema_version = version.schema_version();
    if schema_version == 0 {
        return Err(Error::Config("View schema version must be positive".into()));
    }
    let name = format!("{extension}.{id}");
    if snapshot.entries.contains_key(&name) {
        return Err(Error::Conflict("View is already registered"));
    }
    if snapshot.entries.len() >= 1024 {
        return Err(Error::Limit("too many registered Views"));
    }
    let revision = next_revision(snapshot)?;
    let descriptor = ViewDescriptor {
        name: name.clone(),
        schema_version,
        registration_revision: revision,
        wire: wire.is_some(),
    };
    let registration = Arc::new(version);
    snapshot.entries.insert(
        name,
        Entry {
            descriptor: descriptor.clone(),
            registration: registration.clone(),
            implementation: NativeDefinition::new(view),
            wire,
        },
    );
    snapshot.revision = revision;
    Ok(ViewHandle {
        descriptor,
        identity: identity.clone(),
        registration,
        view: PhantomData,
    })
}

fn entry_in<'a, V: AsyncView>(
    snapshot: &'a ViewSnapshot,
    identity: &Arc<()>,
    handle: &ViewHandle<V>,
) -> Result<&'a Entry> {
    if !Arc::ptr_eq(identity, &handle.identity) {
        return Err(Error::Denied("View belongs to another registry"));
    }
    snapshot
        .entries
        .get(&handle.descriptor.name)
        .filter(|entry| {
            entry.descriptor == handle.descriptor
                && Arc::ptr_eq(&entry.registration, &handle.registration)
        })
        .ok_or(Error::Denied("View registration unavailable"))
}

pub(crate) fn get_in<V: AsyncView>(
    snapshot: &ViewSnapshot,
    identity: &Arc<()>,
    handle: &ViewHandle<V>,
) -> Result<Arc<V>> {
    entry_in(snapshot, identity, handle)?.implementation.get()
}

pub(crate) fn list_in(snapshot: &ViewSnapshot) -> Vec<ViewDescriptor> {
    snapshot
        .entries
        .values()
        .map(|entry| entry.descriptor.clone())
        .collect()
}

pub(crate) fn read_wire_in<R: Send + Sync + 'static>(
    snapshot: &ViewSnapshot,
    name: &str,
    resource: &R,
    query: Value,
    max_bytes: usize,
) -> ViewOutcome {
    let result = (|| {
        let entry = snapshot.entries.get(name).ok_or(ViewFailure::Unknown)?;
        let read = entry.wire.ok_or(ViewFailure::Unavailable)?;
        // An unwinding author callback or codec fails only this wire facet.
        isolated(|| {
            read(
                &entry.implementation,
                resource,
                query,
                max_bytes.min(MAX_VIEW_RESULT_BYTES),
            )
        })
    })();
    match result {
        Ok(value) => ViewOutcome::Ok { value },
        Err(code) => code.into(),
    }
}

impl ViewRegistryReader {
    pub fn get<V: AsyncView>(&self, handle: &ViewHandle<V>) -> Result<Arc<V>> {
        let snapshot = self.reader.snapshot()?;
        get_in(&snapshot.value.views, &self.identity, handle)
    }

    /// One wire facet over a trusted, already-authorized typed projection.
    /// Neither a missing definition nor an execution/encoding failure can
    /// invalidate the caller's core resource read.
    pub fn read_wire<R: Send + Sync + 'static>(
        &self,
        name: &str,
        resource: &R,
        query: Value,
        max_bytes: usize,
    ) -> ViewOutcome {
        match self.reader.snapshot() {
            Ok(snapshot) => read_wire_in(&snapshot.value.views, name, resource, query, max_bytes),
            Err(_) => ViewFailure::Unavailable.into(),
        }
    }
}

fn wire_read<V: View>(
    implementation: &NativeDefinition,
    resource: &dyn Any,
    query: Value,
    max_bytes: usize,
) -> std::result::Result<Value, ViewFailure>
where
    V::Query: DeserializeOwned,
    V::Output: Serialize,
{
    let resource = resource
        .downcast_ref::<V::Resource>()
        .ok_or(ViewFailure::Unknown)?;
    let view = implementation
        .get::<V>()
        .map_err(|_| ViewFailure::Unavailable)?;
    let query = serde_json::from_value(query).map_err(|_| ViewFailure::ExecutionFailed)?;
    let output = view.read(resource, query)?;
    let bytes = crate::limits::bounded_json(&output, max_bytes)
        .map_err(|_| ViewFailure::ExecutionFailed)?;
    serde_json::from_slice(&bytes).map_err(|_| ViewFailure::ExecutionFailed)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Echo;
    impl View for Echo {
        type Resource = String;
        type Query = usize;
        type Output = String;
        fn read(
            &self,
            resource: &String,
            count: usize,
        ) -> std::result::Result<String, ViewFailure> {
            if count > 4 {
                return Err(ViewFailure::Denied);
            }
            Ok(resource.repeat(count))
        }
    }
    #[test]
    fn typed_staged_views_and_bounded_wire_failures() {
        let mut registry = ViewRegistry::new();
        let key = registry
            .register_wire("fixture", "echo", 1, Echo, Some(0))
            .unwrap();
        assert!(registry
            .register_wire("fixture", "echo", 1, Echo, None)
            .is_err());
        assert!(registry
            .register("fixture", "native", 1, Echo, Some(0))
            .is_err());
        let native = registry
            .register("fixture", "native", 1, Echo, Some(1))
            .unwrap();
        let reader = registry.reader().unwrap();
        let resource = "test".to_owned();
        assert_eq!(
            reader.get(&native).unwrap().read(&resource, 2).unwrap(),
            "testtest"
        );
        assert_eq!(
            reader.read_wire("fixture.echo", &resource, 2.into(), 64),
            ViewOutcome::Ok {
                value: "testtest".into()
            }
        );
        for (name, q, limit, code) in [
            ("fixture.missing", 2.into(), 64, ViewFailure::Unknown),
            ("fixture.native", 2.into(), 64, ViewFailure::Unavailable),
            ("fixture.echo", 5.into(), 64, ViewFailure::Denied),
            ("fixture.echo", 2.into(), 4, ViewFailure::ExecutionFailed),
        ] {
            assert_eq!(reader.read_wire(name, &resource, q, limit), code.into());
        }
        assert_eq!(
            reader.read_wire("fixture.echo", &(), 2.into(), 64),
            ViewFailure::Unknown.into()
        );
        let foreign = ViewRegistry::new();
        let foreign_key = foreign
            .register_wire("fixture", "echo", 1, Echo, Some(0))
            .unwrap();
        assert_eq!(foreign_key.descriptor(), key.descriptor());
        assert!(foreign.reader().unwrap().get(&key).is_err());
        let live = reader.get(&key).unwrap();
        assert!(registry.remove(&key, None).is_err());
        drop(reader);
        assert!(registry.remove(&key, None).is_err());
        let weak = Arc::downgrade(&live);
        drop(live);
        assert!(registry.remove(&key, None).is_err());
        drop(weak);
        assert_eq!(registry.remove(&key, Some(2)).unwrap(), 3);
        let replacement = registry
            .register_wire("fixture", "echo", 2, Echo, Some(3))
            .unwrap();
        let reader = registry.reader().unwrap();
        assert!(reader.get(&key).is_err());
        assert_eq!(replacement.descriptor().schema_version, 2);
        assert_eq!(registry.list().unwrap().len(), 2);
    }
}
