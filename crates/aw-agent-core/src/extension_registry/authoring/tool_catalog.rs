use super::{ExtensionRegistration, ExtensionRegistry, ExtensionRegistrySnapshot};
use crate::{
    tool::{CapturedTool, RegisteredTool},
    Agent, ComponentVersion, Error, Result, Tool, ToolRegistry, ToolSource, ToolSpec,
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
}

/// Exact registration identity, not a grant or executable handle.
pub struct ExtensionToolKey<T> {
    name: String,
    registration: Weak<RegisteredTool>,
    implementation: PhantomData<fn() -> T>,
}
impl<T> ExtensionToolKey<T> {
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
                .map(|entry| ExtensionToolKey {
                    name: entry.spec.name.clone(),
                    registration: Arc::downgrade(&entry),
                    implementation: PhantomData,
                })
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
}
impl ExtensionRegistry {
    /// Pin this exact Tool in one Agent's binding view. No ToolPolicy changes.
    pub fn bind_tool<T: Tool + 'static>(
        &self,
        key: &ExtensionToolKey<T>,
        agent: &mut Agent,
    ) -> Result<()> {
        let entry = key
            .entry(&self.owner.current()?.value.authoring.tools)?
            .clone();
        agent.bind_catalog_tool(entry)
    }
}
