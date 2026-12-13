//! Typed realization definitions. A registered driver is implementation,
//! not a Sandbox grant, a launch authorization or a Process owner.
use crate::{
    extension_registry::{DefinitionSnapshot, ExtensionRegistry},
    publication,
    registry::{DriverDefinitions, DriverHandle, StagedRegistry},
    DriverKey, DriverRegistration, DriverVersion, Result,
};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SandboxDriverDescriptor {
    pub driver: DriverKey,
    pub registration_revision: u64,
}

/// Native handle bound to the exact registration and its owning registry.
/// Unrelated additions do not invalidate a live handle.
pub struct SandboxDriverHandle<T>(DriverHandle<SandboxDriverDescriptor, T>);

impl<T> Clone for SandboxDriverHandle<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> SandboxDriverHandle<T> {
    pub fn component_version(&self) -> Option<&DriverVersion> {
        self.0.component_version()
    }

    pub fn descriptor(&self) -> &SandboxDriverDescriptor {
        &self.0.descriptor
    }
}

pub(crate) type SandboxDriverSnapshot = DriverDefinitions<SandboxDriverDescriptor>;

pub(crate) fn register_in<T: Send + Sync + 'static>(
    snapshot: &mut SandboxDriverSnapshot,
    driver: DriverRegistration<DriverKey>,
    implementation: T,
) -> Result<SandboxDriverHandle<T>> {
    snapshot
        .register(driver, implementation, |driver, revision| {
            (
                SandboxDriverDescriptor {
                    driver: driver.clone(),
                    registration_revision: revision,
                },
                (),
            )
        })
        .map(SandboxDriverHandle)
}

pub(crate) fn get_in<T: Send + Sync + 'static>(
    snapshot: &SandboxDriverSnapshot,
    handle: &SandboxDriverHandle<T>,
) -> Result<Arc<T>> {
    snapshot
        .exact(&handle.descriptor().driver, &handle.0)?
        .get()
}

/// One staged native definition leaf. Add-only until the execution owner
/// can prove that no live or unresolved effect depends on a definition.
#[derive(Clone)]
pub struct SandboxDriverRegistry {
    owner: Arc<StagedRegistry<DefinitionSnapshot>>,
}

pub struct SandboxDriverRegistryReader {
    reader: publication::Reader<DefinitionSnapshot>,
}

impl Default for SandboxDriverRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl SandboxDriverRegistry {
    pub fn new() -> Self {
        ExtensionRegistry::new().sandbox_drivers()
    }

    pub(crate) fn from_owner(owner: Arc<StagedRegistry<DefinitionSnapshot>>) -> Self {
        Self { owner }
    }

    pub fn revision(&self) -> Result<u64> {
        Ok(self.owner.current()?.value.sandbox_drivers.revision)
    }

    pub fn reader(&self) -> Result<SandboxDriverRegistryReader> {
        Ok(SandboxDriverRegistryReader {
            reader: self.owner.reader_factory().reader()?,
        })
    }

    pub fn register<T: Send + Sync + 'static>(
        &self,
        driver: impl Into<DriverRegistration<DriverKey>>,
        implementation: T,
    ) -> Result<SandboxDriverHandle<T>> {
        self.register_if(driver, implementation, None)
    }

    pub fn register_if<T: Send + Sync + 'static>(
        &self,
        driver: impl Into<DriverRegistration<DriverKey>>,
        implementation: T,
        expected_revision: Option<u64>,
    ) -> Result<SandboxDriverHandle<T>> {
        let stage = self.owner.stage(
            None,
            |current, _| {
                current
                    .sandbox_drivers
                    .require_revision(expected_revision)?;
                let mut next = current.clone();
                let handle = register_in(&mut next.sandbox_drivers, driver.into(), implementation)?;
                Ok((next, handle))
            },
            |next| next.sandbox_drivers.validate(),
        )?;
        self.owner.publish(stage).map(|(_, handle)| handle)
    }

    pub fn list(&self) -> Result<Vec<SandboxDriverDescriptor>> {
        self.reader()?.list()
    }
}

impl SandboxDriverRegistryReader {
    pub fn revision(&self) -> Result<u64> {
        Ok(self.reader.snapshot()?.value.sandbox_drivers.revision)
    }

    pub fn get<T: Send + Sync + 'static>(&self, handle: &SandboxDriverHandle<T>) -> Result<Arc<T>> {
        get_in(&self.reader.snapshot()?.value.sandbox_drivers, handle)
    }

    pub fn list(&self) -> Result<Vec<SandboxDriverDescriptor>> {
        Ok(self.reader.snapshot()?.value.sandbox_drivers.list())
    }
}
