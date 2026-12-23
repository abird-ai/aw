//! Host-selected Process maintenance on one live Store. No remote launch surface.
use super::{AgentSessionController, Error, NonZeroU64, Result, Service};
use aw_agent_core::extension_registry::ExtensionRegistry;
use aw_extensions::{
    InstalledProcessMembers, ProcessInstallation, ProcessLaunch, ProcessReplacement,
    ProcessWorkOwner,
};
use aw_host::service::InputOwner;
use std::sync::{Arc, TryLockError};

/// Fixed host inventory, selected before admission. Keep the original Services
/// through Agent teardown; rebuilding an idle controller loses custody.
#[derive(Clone)]
pub struct ProcessOwners(Arc<[Service]>);

/// One installation and its original owners across all replacement generations.
pub struct AgentProcess {
    owners: ProcessOwners,
    installation: ProcessInstallation,
}

impl Service {
    /// For a package used exclusively by this Actor. For shared use, select
    /// all Services with `ProcessOwners::new` before admitting any work.
    pub fn guard_process(&self, installation: ProcessInstallation) -> AgentProcess {
        AgentProcess {
            owners: ProcessOwners(Arc::from([self.clone()])),
            installation,
        }
    }
}

impl ProcessOwners {
    /// Select distinct Actors and durable Agents on the same open Store.
    /// This selects no members, grants no access and starts no work.
    pub fn new(owners: &[&Service]) -> Result<Self> {
        let first = owners
            .first()
            .ok_or(Error::Denied("expected a Process owner"))?;
        for (index, owner) in owners.iter().enumerate() {
            if !owner.shares_store(&first.store) {
                return Err(Error::Denied("Process owners must share one live Store"));
            }
            if owners[..index].iter().any(|other| {
                owner.actor == other.actor
                    || (owner.session == other.session && owner.branch == other.branch)
            }) {
                return Err(Error::Conflict("duplicate Process owner"));
            }
        }
        Ok(Self(owners.iter().copied().cloned().collect()))
    }

    pub fn guard_process(&self, installation: ProcessInstallation) -> AgentProcess {
        AgentProcess {
            owners: self.clone(),
            installation,
        }
    }
}

impl ProcessWorkOwner for Service {
    fn with_idle_work<T>(&self, publish: impl FnOnce() -> Result<T>) -> Result<T> {
        with_idle_services(std::slice::from_ref(self), publish)
    }
}

impl ProcessWorkOwner for ProcessOwners {
    fn with_idle_work<T>(&self, publish: impl FnOnce() -> Result<T>) -> Result<T> {
        with_idle_services(&self.0, publish)
    }
}

fn with_idle_services<T>(owners: &[Service], publish: impl FnOnce() -> Result<T>) -> Result<T> {
    // Keep every admission locked until the single registry update returns.
    // Never nest per-Service Store transactions on the same connection.
    let mut admissions = Vec::with_capacity(owners.len());
    for owner in owners {
        let state = owner.state.try_lock().map_err(|err| match err {
            TryLockError::WouldBlock => Error::Conflict("Actor admission busy"),
            TryLockError::Poisoned(_) => Error::Storage("Actor admission lock poisoned"),
        })?;
        if state.poisoned || state.claiming || state.input.is_some() || state.busy {
            return Err(Error::Conflict("Actor admission is not settled"));
        }
        admissions.push(state);
    }
    let actors: Vec<_> = owners.iter().map(|owner| &owner.controller).collect();
    let bindings: Vec<_> = owners.iter().map(InputOwner::binding).collect();
    AgentSessionController::with_idle_actors(&actors, || {
        owners[0].store.with_settled_agents(&bindings, publish)
    })
}

impl AgentProcess {
    /// Current package label, not the registry revision or a grant.
    pub fn package_revision(&self) -> &str {
        self.installation.package_revision()
    }

    pub fn members(&self) -> &InstalledProcessMembers {
        self.installation.members()
    }

    pub fn retired(&self) -> Result<bool> {
        self.installation.retired()
    }

    /// Remove the live package only after every assigned Actor and its work drain.
    /// Suspend Handlers explicitly. No new peer is launched.
    pub fn withdraw(&self, registry: &mut ExtensionRegistry, expected: u64) -> Result<u64> {
        self.installation
            .withdraw_with(registry, expected, &self.owners)
    }

    /// Replace in place, keeping every original work owner. Stop admission,
    /// suspend Handlers and drain pins first. Failure leaves the selection
    /// unchanged. On success bind and authorize the new members explicitly.
    pub async fn replace<'a>(
        &mut self,
        registry: &mut ExtensionRegistry,
        expected_revision: u64,
        launch: impl Into<ProcessLaunch<'a>>,
        epoch: Option<NonZeroU64>,
        operation: ProcessReplacement<'_>,
    ) -> Result<()> {
        self.installation = self
            .installation
            .replace(
                registry,
                expected_revision,
                launch.into(),
                epoch,
                operation,
                &self.owners,
            )
            .await?;
        Ok(())
    }
}
