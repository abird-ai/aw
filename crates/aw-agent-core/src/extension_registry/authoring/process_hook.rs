use super::{
    DefinitionName, ExtensionRegistration, ExtensionRegistry, ExtensionRegistrySnapshot,
    ExtensionUpdate, ProcessHookDecision, ProcessHookHandle,
};
use crate::{ComponentVersion, Result};
use std::sync::Arc;

/// Only fields the host releases for this prepared pipe launch. No command,
/// arguments, environment, working directory, credentials or spawn token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreparedProcessInfo {
    pub stdin_open: bool,
}

/// Trusted native hook; not an Agent Hook hosted by a Process Extension.
pub trait ProcessHook: Send + Sync + 'static {
    fn before_launch(&self, request: PreparedProcessInfo) -> ProcessHookDecision;
}

impl ExtensionRegistration<'_> {
    pub fn process_hook<H: ProcessHook>(
        &mut self,
        id: &str,
        version: ComponentVersion,
        hook: Arc<H>,
    ) -> Result<ProcessHookHandle<H>> {
        let result = self
            .snapshot
            .authoring
            .process_hooks
            .insert(self.extension, id, version, hook)
            .map(|name| ProcessHookHandle(name, std::marker::PhantomData));
        self.contribution(result)
    }
}

impl ExtensionRegistrySnapshot {
    pub fn process_hooks(&self) -> impl ExactSizeIterator<Item = &DefinitionName> {
        self.version.value.authoring.process_hooks.names()
    }
    pub fn process_hook_revision(&self) -> u64 {
        self.version.value.authoring.process_hooks.revision
    }
}

impl ExtensionRegistry {
    /// Host selects the exact registered implementation for this one preflight.
    /// A successful check is neither a launch permit nor durable activation.
    pub fn check_process_launch<H: ProcessHook>(
        &self,
        key: &ProcessHookHandle<H>,
        request: PreparedProcessInfo,
    ) -> Result<()> {
        let hook: Arc<H> = self
            .owner
            .current()?
            .value
            .authoring
            .process_hooks
            .get(&key.0)?;
        ProcessHookDecision::check(
            || hook.before_launch(request),
            "native ProcessHook vetoed launch",
            "native ProcessHook failed",
        )
    }

    pub fn remove_process_hook<H: ProcessHook>(
        &mut self,
        key: &ProcessHookHandle<H>,
        expected: Option<u64>,
    ) -> Result<u64> {
        self.withdraw_authored(&key.name().extension, expected, |edit| {
            edit.remove_process_hook(key)
        })
    }
}

impl ExtensionUpdate<'_> {
    pub fn remove_process_hook<H: ProcessHook>(
        &mut self,
        key: &ProcessHookHandle<H>,
    ) -> Result<()> {
        self.edit(&key.name().extension, |s| {
            s.authoring.process_hooks.remove(&key.0)
        })
    }
}
