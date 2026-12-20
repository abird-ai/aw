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

impl ExtensionRegistration<'_> {
    pub fn tool<T: Tool + 'static>(
        &mut self,
        prepared: PreparedExtensionTool<T>,
    ) -> Result<ExtensionToolKey<T>> {
        let result = if prepared.definition.source.id == self.extension {
            Arc::make_mut(&mut self.snapshot.authoring.tools)
                .insert_captured(prepared.definition)
                .map(ExtensionToolKey::from_entry)
        } else {
            Err(Error::Denied("Tool source belongs to another extension"))
        };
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
    /// Replace an exact, idle Tool from the original catalog. Removal followed
    /// by re-addition would allow a retired source epoch to keep its grants.
    pub fn replace_tool<T: Tool + 'static, U: Tool + 'static>(
        &mut self,
        key: &ExtensionToolKey<T>,
        replacement: PreparedExtensionTool<U>,
    ) -> Result<ExtensionToolKey<U>> {
        let base = &self.base.authoring.tools;
        let extension = self.registration.extension;
        let result = (|| {
            let tools = &mut self.registration.snapshot.authoring.tools;
            let original = key.entry(base)?;
            key.entry(tools)?;
            let next = replacement.definition;
            if original.source.id != extension
                || next.spec.name != original.spec.name
                || next.source.id != original.source.id
                || next.local_id != original.local_id
                || next.source.epoch <= original.source.epoch
            {
                return Err(Error::Denied(
                    "Tool replacement requires the same name/source and a newer epoch",
                ));
            }
            // A previous edit may have copied the catalog. Only the base
            // and that private candidate may hold the original entry.
            let pins = if Arc::ptr_eq(base, tools) { 1 } else { 2 };
            require_catalog_pins(original, pins)?;
            let catalog = Arc::make_mut(tools);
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
