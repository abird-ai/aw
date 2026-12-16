use super::{
    DefinitionName, ExtensionRegistration, ExtensionRegistry, ExtensionRegistrySnapshot,
    ExtensionUpdate, PreflightDecision, ProviderHookHandle,
};
use crate::{ComponentVersion, ProviderSelection, Result};
use std::sync::Arc;

/// Read-only field explicitly released to the selected native hook. No headers,
/// account identifiers, messages, evidence, options or transport handle.
#[derive(Clone, Copy, Debug)]
pub struct PreparedProviderInfo<'a> {
    pub model: &'a str,
}

pub trait ProviderHook: Send + Sync + 'static {
    fn before_request(&self, request: PreparedProviderInfo<'_>) -> PreflightDecision;
}

/// One request, original payer. Holding these pins is not dispatch authority.
pub struct SelectedProviderHook<'a> {
    pub(crate) payer: &'a ProviderSelection,
    pub(crate) hook: Arc<dyn ProviderHook>,
}

impl ExtensionRegistration<'_> {
    pub fn provider_hook<H: ProviderHook>(
        &mut self,
        id: &str,
        version: ComponentVersion,
        hook: Arc<H>,
    ) -> Result<ProviderHookHandle<H>> {
        let result = self
            .snapshot
            .authoring
            .provider_hooks
            .insert(self.extension, id, version, hook)
            .map(|name| ProviderHookHandle(name, std::marker::PhantomData));
        self.contribution(result)
    }
}

impl ExtensionRegistrySnapshot {
    pub fn provider_hooks(&self) -> impl ExactSizeIterator<Item = &DefinitionName> {
        self.version.value.authoring.provider_hooks.names()
    }
    pub fn provider_hook_revision(&self) -> u64 {
        self.version.value.authoring.provider_hooks.revision
    }
}

impl ExtensionRegistry {
    /// Opt in to release the selected model for one authorized request. No
    /// callback until the executor verifies the journal intent and live payer.
    pub fn select_provider_hook<'a, H: ProviderHook>(
        &self,
        key: &ProviderHookHandle<H>,
        payer: &'a ProviderSelection,
    ) -> Result<SelectedProviderHook<'a>> {
        let hook: Arc<H> = self
            .owner
            .current()?
            .value
            .authoring
            .provider_hooks
            .get(&key.0)?;
        payer.revalidate()?;
        Ok(SelectedProviderHook { payer, hook })
    }

    pub fn remove_provider_hook<H: ProviderHook>(
        &mut self,
        key: &ProviderHookHandle<H>,
        expected: Option<u64>,
    ) -> Result<u64> {
        self.withdraw_authored(&key.name().extension, expected, |edit| {
            edit.remove_provider_hook(key)
        })
    }
}

impl ExtensionUpdate<'_> {
    pub fn remove_provider_hook<H: ProviderHook>(
        &mut self,
        key: &ProviderHookHandle<H>,
    ) -> Result<()> {
        self.edit(&key.name().extension, |s| {
            s.authoring.provider_hooks.remove(&key.0)
        })
    }
}
