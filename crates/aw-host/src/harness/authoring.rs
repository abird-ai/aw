//! Fixed native dependencies. Checked lookup retains the original value/owner,
//! not a root or authority to execute, load project sources or resolve secrets.
use super::{ComponentRef, ComponentRole, SnapshotResolver};
use aw_agent_core::{
    extension_registry::authoring::{Action, ActionHandle, ResourceHandle},
    Result,
};
use std::sync::Arc;

impl SnapshotResolver<'_> {
    pub fn action<A: Action>(
        &mut self,
        reference: &ComponentRef,
        handle: &ActionHandle<A>,
    ) -> Result<Arc<A>> {
        let result = (|| {
            let index = self.declared(reference, ComponentRole::Action)?;
            let name = handle.name();
            Self::validate_version(reference, &name.extension, &name.id, Some(&name.version))?;
            Ok((index, self.snapshot.action(handle)?))
        })();
        self.record(result, |action| action.clone())
    }

    pub fn resource<T: Send + Sync + 'static>(
        &mut self,
        reference: &ComponentRef,
        handle: &ResourceHandle<T>,
    ) -> Result<Arc<T>> {
        let result = (|| {
            let index = self.declared(reference, ComponentRole::Resource)?;
            let name = handle.name();
            Self::validate_version(reference, &name.extension, &name.id, Some(&name.version))?;
            Ok((index, self.snapshot.resource(handle)?))
        })();
        self.record(result, |content| content.clone())
    }
}

#[cfg(feature = "native-ui")]
use aw_agent_core::{
    extension_registry::authoring::{ui::settings::SettingDefinition, PinnedSetting},
    Error,
};

#[cfg(feature = "native-ui")]
impl SnapshotResolver<'_> {
    /// Only an immutable definition. A prepared pin does not retain a config
    /// layer. Live typed reads still need the current owner's exact key.
    pub fn setting<T>(
        &mut self,
        reference: &ComponentRef,
        setting: &PinnedSetting<T>,
    ) -> Result<Arc<SettingDefinition>> {
        let result = (|| {
            let index = self.declared(reference, ComponentRole::Setting)?;
            let def = self
                .snapshot
                .settings()
                .retain_definition(setting.key())
                .map_err(|_| Error::Unavailable("setting not in snapshot"))?;
            Self::validate_version(
                reference,
                &def.extension,
                &def.name,
                Some(setting.version()),
            )?;
            Ok((index, def))
        })();
        self.record(result, |definition| definition.clone())
    }
}
