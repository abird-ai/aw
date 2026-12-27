use super::{ExtensionRegistration, ExtensionRegistry, ExtensionRegistrySnapshot, ExtensionUpdate};
use crate::{
    tool::{CapturedTool, RegisteredTool},
    Agent, ComponentVersion, Error, Hook, HookKey, Result, Tool, ToolRegistry, ToolSource,
    ToolSpec,
};
use aw_agent_kernel::capability::SourceKind;
use std::{
    marker::PhantomData,
    sync::{Arc, Weak},
};

// Keep the last withdrawn epoch per grant identity, not the implementation.
// Never evict a floor: host policies can outlive any one catalog publication.
pub(super) type RetiredTools = std::collections::BTreeMap<(String, String), u64>;
const MAX_TOOL_IDENTITIES: usize = 256;

/// Host prepares an Extension-origin definition and supplies its source epoch.
/// Capture may call native metadata methods. Publication and binding do not.
pub struct PreparedExtensionTool<T> {
    definition: CapturedTool,
    implementation: PhantomData<fn() -> T>,
}
impl<T: Tool + 'static> PreparedExtensionTool<T> {
    pub fn new(
        extension: &str,
        epoch: u64,
        version: ComponentVersion,
        tool: Arc<T>,
    ) -> Result<Self> {
        let source = ToolSource::new(SourceKind::Extension, extension, epoch)?;
        Ok(Self {
            definition: CapturedTool::capture(tool, source, Some(version))?,
            implementation: PhantomData,
        })
    }

    /// Retain the exact local member when the ToolSpec uses a qualified name.
    pub fn with_local_id(mut self, id: &str) -> Result<Self> {
        crate::registry::validate_local_id(id)?;
        self.definition.local_id = Some(id.into());
        Ok(self)
    }
}

/// Exact registration identity, not a grant or executable handle.
pub struct ExtensionToolKey<T> {
    name: String,
    registration: Weak<RegisteredTool>,
    implementation: PhantomData<fn() -> T>,
}
impl<T> ExtensionToolKey<T> {
    fn from_entry(entry: Arc<RegisteredTool>) -> Self {
        Self {
            name: entry.spec.name.clone(),
            registration: Arc::downgrade(&entry),
            implementation: PhantomData,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }
    fn entry<'a>(&self, catalog: &'a ToolRegistry) -> Result<&'a Arc<RegisteredTool>> {
        catalog
            .tools
            .get(&self.name)
            .filter(|entry| std::ptr::eq(Arc::as_ptr(entry), self.registration.as_ptr()))
            .ok_or(Error::Unavailable("native Tool not in catalog"))
    }
}
impl<T> Clone for ExtensionToolKey<T> {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            registration: self.registration.clone(),
            implementation: PhantomData,
        }
    }
}

// Only a new live registration can take over a withdrawn identity.
fn check_withdrawal(
    retired: &RetiredTools,
    extension: &str,
    name: &str,
    epoch: u64,
) -> Result<Option<(String, String)>> {
    if retired.is_empty() {
        return Ok(None);
    }
    let identity = (extension.to_owned(), name.to_owned());
    match retired.get(&identity) {
        Some(floor) if epoch <= *floor => Err(Error::Denied(
            "withdrawn Tool requires a newer source epoch",
        )),
        Some(_) => Ok(Some(identity)),
        None => Ok(None),
    }
}

impl ExtensionRegistration<'_> {
    pub fn tool<T: Tool + 'static>(
        &mut self,
        prepared: PreparedExtensionTool<T>,
    ) -> Result<ExtensionToolKey<T>> {
        let next = prepared.definition;
        let catalog = &mut self.snapshot.authoring;
        let result = (|| {
            if next.source.id != self.extension {
                return Err(Error::Denied("Tool source belongs to another extension"));
            }
            let retired = &mut catalog.retired_tools;
            if let Some(identity) =
                check_withdrawal(retired, &next.source.id, &next.spec.name, next.source.epoch)?
            {
                // The live registration now enforces the higher floor.
                Arc::make_mut(retired).remove(&identity);
            } else if !retired.is_empty()
                && retired.len() + catalog.tools.tools.len() >= MAX_TOOL_IDENTITIES
            {
                // Reserve space on admission, never strand a live Tool.
                return Err(Error::Limit("extension Tool identities exhausted"));
            }
            Arc::make_mut(&mut catalog.tools)
                .insert_captured(next)
                .map(ExtensionToolKey::from_entry)
        })();
        self.contribution(result)
    }
}
impl ExtensionRegistrySnapshot {
    /// Catalog metadata only, not a model-visible or callable Tool list.
    pub fn registered_tools(&self) -> impl ExactSizeIterator<Item = &ToolSpec> {
        self.version
            .value
            .authoring
            .tools
            .tools
            .values()
            .map(|entry| &entry.spec)
    }
    pub fn tool_revision(&self) -> u64 {
        self.version.value.authoring.tools.revision()
    }
    pub fn tool_spec<T>(&self, key: &ExtensionToolKey<T>) -> Result<&ToolSpec> {
        Ok(&key.entry(&self.version.value.authoring.tools)?.spec)
    }

    /// Check only the withdrawal floor for this exact source and registered
    /// Tool name. Not a reservation or grant; publication checks again.
    pub fn check_withdrawn_tool_epoch(
        &self,
        extension: &str,
        name: &str,
        epoch: u64,
    ) -> Result<()> {
        check_withdrawal(
            &self.version.value.authoring.retired_tools,
            extension,
            name,
            epoch,
        )?;
        Ok(())
    }

    /// Reject a known pin beyond this catalog before preparing a replacement.
    /// This is not a reservation; the root update must check again.
    pub fn require_tool_unbound<T>(&self, key: &ExtensionToolKey<T>) -> Result<()> {
        require_catalog_pins(key.entry(&self.version.value.authoring.tools)?, 1)
    }
}

fn require_catalog_pins(entry: &Arc<RegisteredTool>, expected: usize) -> Result<()> {
    if Arc::strong_count(entry) != expected {
        return Err(Error::Conflict("Tool registration still has live bindings"));
    }
    Ok(())
}

impl ExtensionUpdate<'_> {
    fn idle_tool<T>(&self, key: &ExtensionToolKey<T>) -> Result<&RegisteredTool> {
        let base = &self.base.authoring.tools;
        let tools = &self.registration.snapshot.authoring.tools;
        let original = key.entry(base)?;
        key.entry(tools)?;
        if original.source.id != self.registration.extension {
            return Err(Error::Denied("Tool source belongs to another extension"));
        }
        // Earlier edits can have copied the catalog. Only the base and
        // that private candidate may hold the original registration.
        let pins = if Arc::ptr_eq(base, tools) { 1 } else { 2 };
        require_catalog_pins(original, pins)?;
        Ok(original)
    }

    /// Withdraw an exact, idle registration. Reinstalling this name under
    /// the same extension requires a newer epoch, even in the same update.
    pub fn remove_tool<T>(&mut self, key: &ExtensionToolKey<T>) -> Result<()> {
        let result = (|| {
            let original = self.idle_tool(key)?;
            let identity = (original.source.id.clone(), key.name.clone());
            let epoch = original.source.epoch;
            let catalog = &mut self.registration.snapshot.authoring;
            Arc::make_mut(&mut catalog.tools).remove_catalog_entry(key.name())?;
            Arc::make_mut(&mut catalog.retired_tools).insert(identity, epoch);
            Ok(())
        })();
        self.registration.contribution(result)
    }

    /// Replace an exact, idle Tool from the original catalog in one revision.
    pub fn replace_tool<T: Tool + 'static, U: Tool + 'static>(
        &mut self,
        key: &ExtensionToolKey<T>,
        replacement: PreparedExtensionTool<U>,
    ) -> Result<ExtensionToolKey<U>> {
        let result = (|| {
            let original = self.idle_tool(key)?;
            let next = replacement.definition;
            if next.spec.name != original.spec.name
                || next.source.id != original.source.id
                || next.local_id != original.local_id
                || next.source.epoch <= original.source.epoch
            {
                return Err(Error::Denied(
                    "Tool replacement requires the same name/source and a newer epoch",
                ));
            }
            let catalog = Arc::make_mut(&mut self.registration.snapshot.authoring.tools);
            catalog.tools.remove(key.name());
            catalog
                .insert_captured(next)
                .map(ExtensionToolKey::from_entry)
        })();
        self.registration.contribution(result)
    }
}

impl ExtensionRegistry {
    /// Replace only an idle registration of the same Tool at a newer host
    /// source epoch. Existing grants cannot match the replacement. Neither an
    /// idle Agent binding nor a retained ToolSelection is quiescent custody.
    pub fn replace_tool<T: Tool + 'static, U: Tool + 'static>(
        &mut self,
        key: &ExtensionToolKey<T>,
        expected: u64,
        replacement: PreparedExtensionTool<U>,
    ) -> Result<ExtensionToolKey<U>> {
        let extension = replacement.definition.source.id.clone();
        let (_, key) = self.update(&extension, expected, |edit| {
            edit.replace_tool(key, replacement)
        })?;
        Ok(key)
    }

    /// Pin this exact Tool in one Agent's binding view. No ToolPolicy changes.
    pub fn bind_tool<T: Tool + 'static>(
        &self,
        key: &ExtensionToolKey<T>,
        agent: &mut Agent,
    ) -> Result<()> {
        let entry = key
            .entry(&self.owner.current()?.value.authoring.tools)?
            .clone();
        agent.install_source_entries(Vec::new(), Vec::new(), Vec::new(), std::iter::once(entry))
    }

    /// Resolve one exact set from the current root. Selecting Hooks activates
    /// them in caller order; Tools remain ungranted. No partial Agent update.
    pub fn bind_agent_set<T: Tool + 'static, H: Hook + 'static>(
        &self,
        agent: &mut Agent,
        tools: &[ExtensionToolKey<T>],
        hooks: &[HookKey<H>],
    ) -> Result<()> {
        let snapshot = self.snapshot()?;
        let catalog = &snapshot.version.value.authoring.tools;
        if tools.len() > catalog.tools.len() || hooks.len() > crate::limits::MAX_AGENT_HOOKS {
            return Err(Error::Limit("too many selected Agent definitions"));
        }
        let entries = tools
            .iter()
            .map(|key| key.entry(catalog).cloned())
            .collect::<Result<Vec<_>>>()?;
        let hooks = hooks
            .iter()
            .map(|key| Ok(snapshot.hook(key)? as Arc<dyn Hook>))
            .collect::<Result<_>>()?;
        drop(snapshot);
        agent.install_source_entries(hooks, Vec::new(), Vec::new(), entries.into_iter())
    }
}
