//! Explicit restart of one complete ABI 3 executable offer. No launch options,
//! releases, in-flight inputs, bindings or durable activation are retained.
use super::{
    prepare_callbacks, select_offer, Error, ExtensionRegistry, InstalledProcessMembers, Offer,
    ProcessLaunch, Result, SelectedProcessMembers, Target,
};
use crate::Client;
#[cfg(feature = "native-ui")]
use aw_agent_core::extension_registry::authoring::{ui::Slot, StatusKey};
use aw_control::process_extension::Declaration;
use std::{
    num::NonZeroU64,
    sync::{Arc, Weak},
};

/// Exact installed keys and bounded declaration contract for one Process.
/// The weak observation does not keep a child or registry alive. Only the
/// original registry can validate these keys; a name or PID is insufficient.
pub struct ProcessInstallation {
    members: InstalledProcessMembers,
    #[cfg(feature = "native-ui")]
    status: Option<StatusKey<crate::ProcessStatus>>,
    client: Weak<Client>,
    declarations: Box<[Arc<Declaration>]>,
    epoch: Option<NonZeroU64>,
    sandboxed: bool,
}

impl ProcessInstallation {
    /// Like `install_process_members`, retaining an immutable restart selection.
    pub async fn install<'a>(
        registry: &ExtensionRegistry,
        expected_revision: u64,
        launch: impl Into<ProcessLaunch<'a>>,
        selection: SelectedProcessMembers<'_>,
    ) -> Result<Self> {
        let handlers = selection.handlers;
        let offer =
            select_offer(registry, expected_revision, launch.into(), selection, &[]).await?;
        Self::publish(
            offer,
            Target::Install(registry, handlers),
            expected_revision,
            #[cfg(feature = "native-ui")]
            None,
        )
    }

    /// Select one exact UI declaration and host status slot alongside any
    /// executable siblings. No other host-bound definitions or Action bindings.
    #[cfg(feature = "native-ui")]
    pub async fn install_with_status<'a>(
        registry: &ExtensionRegistry,
        expected_revision: u64,
        launch: impl Into<ProcessLaunch<'a>>,
        selection: SelectedProcessMembers<'_>,
        status: &Declaration,
        slot: Slot,
    ) -> Result<Self> {
        if status.definition.role != super::Role::Ui || !slot.is_status() {
            return Err(Error::Denied("expected a UI renderer and status slot"));
        }
        let handlers = selection.handlers;
        let offer = select_offer(
            registry,
            expected_revision,
            launch.into(),
            selection,
            std::slice::from_ref(status),
        )
        .await?;
        Self::publish(
            offer,
            Target::Install(registry, handlers),
            expected_revision,
            Some((status.definition.id.as_str(), slot)),
        )
    }

    fn publish(
        offer: Offer,
        target: Target<'_>,
        expected_revision: u64,
        #[cfg(feature = "native-ui")] status: Option<(&str, Slot)>,
    ) -> Result<Self> {
        // Describe already checked the exact contract. Retain declarations
        // without copying their schemas or holding a callback or Process.
        let declarations = offer
            .callbacks
            .iter()
            .map(|c| c.retain_declaration())
            .collect();
        let client = Arc::downgrade(&offer.callbacks[0].client);
        let epoch = offer.epoch;
        let sandboxed = offer.extension.sandboxed;
        #[cfg(feature = "native-ui")]
        let (members, status) = offer.publish(target, expected_revision, |stage| {
            status.map(|(id, slot)| stage.status(id, slot)).transpose()
        })?;
        #[cfg(not(feature = "native-ui"))]
        let (members, ()) = offer.publish(target, expected_revision, |_| Ok(()))?;
        Ok(Self {
            members,
            #[cfg(feature = "native-ui")]
            status,
            client,
            declarations,
            epoch,
            sandboxed,
        })
    }

    /// Manifest order within each role, as for the ordinary installer.
    pub fn members(&self) -> &InstalledProcessMembers {
        &self.members
    }

    /// Presentation key only. Authorize each projection and bind Actions separately.
    #[cfg(feature = "native-ui")]
    pub fn status(&self) -> Option<&StatusKey<crate::ProcessStatus>> {
        self.status.as_ref()
    }

    /// Busy is not loss. Observation failure does not authorize a restart.
    pub fn retired(&self) -> Result<bool> {
        self.client
            .upgrade()
            .ok_or(Error::Unavailable("original Process no longer installed"))?
            .retired()
    }

    fn preflight(
        &self,
        registry: &ExtensionRegistry,
        expected: u64,
        epoch: Option<NonZeroU64>,
    ) -> Result<()> {
        match (self.epoch, epoch) {
            (None, None) => (),
            (Some(old), Some(new)) if new > old => (),
            _ => {
                return Err(Error::Denied(
                    "restart requires a fresh epoch exactly when Tools are installed",
                ))
            }
        }
        let snapshot = registry.snapshot()?;
        if snapshot.revision() != expected {
            return Err(Error::Conflict("stale callback installation revision"));
        }
        #[cfg(feature = "native-ui")]
        if let Some(status) = self.status() {
            snapshot.require_ui(status.key())?;
        }
        for key in &self.members.hooks {
            snapshot.hook_descriptor(key)?;
        }
        for key in &self.members.agent_views {
            snapshot.view(key)?;
        }
        for key in &self.members.callbacks.actions {
            snapshot.action(key)?;
        }
        for key in &self.members.callbacks.handlers {
            snapshot.event_handler_descriptor(key)?;
        }
        if let Some(keys) = &self.members.inert {
            keys.require(&snapshot)?;
        }
        if !self.retired()? {
            return Err(Error::Conflict("selected callback process has not retired"));
        }
        for key in &self.members.tools {
            snapshot.require_tool_unbound(key)?;
        }
        Ok(())
    }

    /// After inspecting uncertain effects and suspending attached Handlers,
    /// explicitly select a pinned peer. Require the original declarations in
    /// any order, and a strictly newer host epoch iff there are Tools. Release
    /// native pins first. A sandboxed peer cannot restart on the trusted host.
    /// Success neither replays work nor grants or reattaches.
    pub async fn restart<'a>(
        &self,
        registry: &mut ExtensionRegistry,
        expected_revision: u64,
        launch: impl Into<ProcessLaunch<'a>>,
        epoch: Option<NonZeroU64>,
    ) -> Result<Self> {
        let launch = launch.into();
        if self.sandboxed && !launch.sandboxed() {
            return Err(Error::Denied(
                "cannot restart a sandboxed extension on the host",
            ));
        }
        self.preflight(registry, expected_revision, epoch)?;
        let owner = &self.declarations[0].definition.owner;
        let (extension, callbacks) = prepare_callbacks(
            registry,
            expected_revision,
            launch,
            Some(owner),
            self.declarations.iter().map(Arc::as_ref),
            |declarations| {
                // Describe already matched every original declaration.
                if declarations.len() != self.declarations.len() {
                    return Err(Error::Denied("unexpected additional Process definitions"));
                }
                Ok(())
            },
        )
        .await?;
        Self::publish(
            Offer {
                extension,
                callbacks,
                epoch,
            },
            Target::Restart(registry, self),
            expected_revision,
            #[cfg(feature = "native-ui")]
            self.status()
                .map(|key| (key.name().id.as_str(), key.slot())),
        )
    }
}
