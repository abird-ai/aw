//! Explicit replacement of one complete ABI 3 executable offer. No launch options,
//! releases, in-flight inputs, bindings or durable activation are retained.
use super::{
    prepare_callbacks, select_offer, Error, ExtensionRegistry, InstalledProcessMembers, Offer,
    PackagePin, ProcessLaunch, Result, SelectedProcessMembers, Target,
};
use crate::Client;
#[cfg(feature = "native-ui")]
use aw_agent_core::extension_registry::authoring::{ui::Slot, StatusKey};
use aw_agent_core::{ExtensionRegistrySnapshot, ExtensionUpdate};
use aw_control::process_extension::{Declaration, DefinitionRef, Role, Token};
use std::{
    num::NonZeroU64,
    sync::{Arc, Weak},
};

/// Synchronous maintenance boundary for work not covered by registry pins.
/// Cover the same complete set of original owners on every check. Call
/// `publish` once with all held idle and return its result unchanged. Never
/// wait for drain or carry locks between checks (including across describe).
pub trait ProcessWorkOwner {
    fn with_idle_work<T>(&self, publish: impl FnOnce() -> Result<T>) -> Result<T>;
}

struct PinsOnly;
impl ProcessWorkOwner for PinsOnly {
    fn with_idle_work<T>(&self, publish: impl FnOnce() -> Result<T>) -> Result<T> {
        publish()
    }
}

/// Host-selected operation. Loss recovery never accepts changed declarations.
pub enum ProcessReplacement<'a> {
    Restart,
    Reload(&'a [DefinitionRef]),
}

/// Exact installed keys and bounded declaration contract for one Process.
/// The weak observation does not keep a child or registry alive. Only the
/// original registry can validate these keys; a name or PID is insufficient.
pub struct ProcessInstallation {
    members: InstalledProcessMembers,
    #[cfg(feature = "native-ui")]
    status: Option<StatusKey<crate::ProcessStatus>>,
    client: Weak<Client>,
    revision: Token,
    declarations: Box<[Arc<Declaration>]>,
    epoch: Option<NonZeroU64>,
    sandboxed: bool,
    domain: Option<aw_agent_core::ResourceDomain>,
}

impl ProcessInstallation {
    /// Like `install_process_actions`, retaining the entire Action-only offer
    /// for exact restart, explicit reload or atomic withdrawal. Use `install`
    /// when the host also requires individual member pins at initial selection.
    pub async fn install_actions<'a>(
        registry: &ExtensionRegistry,
        expected_revision: u64,
        launch: impl Into<ProcessLaunch<'a>>,
    ) -> Result<Self> {
        let offer = Offer::action_only(registry, expected_revision, launch.into()).await?;
        Self::publish(
            offer,
            Target::Install(registry, &[]),
            expected_revision,
            #[cfg(feature = "native-ui")]
            None,
        )
    }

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
        let revision = offer.extension.revision.clone();
        let epoch = offer.epoch;
        let sandboxed = offer.extension.sandboxed;
        let domain = offer.extension.domain.clone();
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
            revision,
            declarations,
            epoch,
            sandboxed,
            domain,
        })
    }

    pub fn resource_domain(&self) -> Option<&aw_agent_core::ResourceDomain> {
        self.domain.as_ref()
    }

    /// Selected manifest label, not executable attestation or the registry generation.
    pub fn package_revision(&self) -> &str {
        self.revision.as_str()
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
        registry: &mut ExtensionRegistry,
        expected: u64,
        replacement: Option<&ProcessReplacement<'_>>,
    ) -> Result<ExtensionRegistrySnapshot> {
        let snapshot = registry.maintenance_snapshot()?;
        if snapshot.revision() != expected {
            return Err(Error::Conflict("stale callback installation revision"));
        }
        #[cfg(feature = "native-ui")]
        if let Some(status) = self.status() {
            snapshot.require_ui(status.key())?;
        }
        if let Some(keys) = &self.members.inert {
            keys.require(&snapshot)?;
        }
        for key in &self.members.tools {
            snapshot.require_tool_unbound(key)?;
        }
        // Describe runs executable code. Reject known pins before launch.
        // Withdrawal only validates identity here; removal always checks custody.
        for key in &self.members.hooks {
            if replacement.is_some() {
                snapshot.require_idle_hook(key)?;
            } else {
                snapshot.hook_descriptor(key)?;
            }
        }
        for key in &self.members.agent_views {
            if replacement.is_some() {
                snapshot.require_idle_view(key)?;
            } else {
                snapshot.view(key)?;
            }
        }
        for key in &self.members.callbacks.actions {
            if replacement.is_some() {
                snapshot.require_idle_action(key)?;
            } else {
                snapshot.action(key)?;
            }
        }
        for key in &self.members.callbacks.handlers {
            if matches!(replacement, Some(ProcessReplacement::Reload(_))) {
                snapshot.require_idle_event_handler(key)?;
            } else {
                // After loss a suspended binding may still observe its retired executor.
                snapshot.event_handler_descriptor(key)?;
            }
        }
        Ok(snapshot)
    }

    pub(super) fn remove_callbacks(
        &self,
        edit: &mut ExtensionUpdate<'_>,
        live: bool,
    ) -> Result<()> {
        #[cfg(feature = "native-ui")]
        if let Some(status) = self.status() {
            edit.remove_ui(status.key())?;
        }
        for key in &self.members.hooks {
            edit.remove_hook(key)?;
        }
        for key in &self.members.agent_views {
            edit.remove_view(key)?;
        }
        for key in &self.members.callbacks.actions {
            edit.remove_action(key)?;
        }
        for key in &self.members.callbacks.handlers {
            if live {
                edit.remove_idle_event_handler(key)?;
            } else {
                edit.remove_event_handler(key)?;
            }
        }
        Ok(())
    }

    /// Withdraw this live, idle offer in one generation. Stop admission,
    /// suspend attached Handlers and drain all users first. If work can
    /// outlive registry pins, use `withdraw_with` and its original owner.
    /// No launch, grant change, receipt settlement or durable State deletion.
    pub fn withdraw(&self, registry: &mut ExtensionRegistry, expected: u64) -> Result<u64> {
        self.withdraw_with(registry, expected, &PinsOnly)
    }

    /// As `withdraw`, holding all original work owners through publication.
    /// A refused update leaves every registration in place.
    pub fn withdraw_with(
        &self,
        registry: &mut ExtensionRegistry,
        expected: u64,
        work: &impl ProcessWorkOwner,
    ) -> Result<u64> {
        // Defer Process cleanup and host State/Resource destructors until
        // after the work owner's locks are released. No lookup rights remain.
        let _retained = self
            .preflight(registry, expected, None)?
            .into_retirement_guard();
        let client = self.live_peer()?;
        let extension = self.declarations[0].definition.owner.as_str();
        work.with_idle_work(|| {
            registry
                .update_checked(
                    extension,
                    expected,
                    |edit| {
                        self.remove_callbacks(edit, true)?;
                        for key in &self.members.tools {
                            edit.remove_tool(key)?;
                        }
                        if let Some(keys) = &self.members.inert {
                            keys.remove(edit)?;
                        }
                        Ok(())
                    },
                    || super::require_idle_peer(&client),
                )
                .map(|(revision, ())| revision)
        })
    }

    fn live_peer(&self) -> Result<Arc<Client>> {
        let client = self
            .client
            .upgrade()
            .ok_or(Error::Unavailable("original Process no longer installed"))?;
        super::require_idle_peer(&client)?;
        Ok(client)
    }

    /// After inspecting uncertain effects and suspending attached Handlers,
    /// select the original package revision. Require the same declarations in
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
        self.replace(
            registry,
            expected_revision,
            launch.into(),
            epoch,
            ProcessReplacement::Restart,
            &PinsOnly,
        )
        .await
    }

    /// Planned live replacement from trusted host configuration. Never accept
    /// launch options or pins from a callback or remote request. Supply only
    /// changed implementation pins. Handler identity, State, schemas, ports,
    /// interfaces and the member set must remain identical.
    ///
    /// Stop admission, suspend Handlers and release all binding custody first,
    /// including retained Tool selections for Jobs and parked continuations.
    /// Conflict does not queue a retry. Reauthorize after successful publication.
    pub async fn reload<'a>(
        &self,
        registry: &mut ExtensionRegistry,
        expected_revision: u64,
        launch: impl Into<ProcessLaunch<'a>>,
        epoch: Option<NonZeroU64>,
        changes: &[DefinitionRef],
    ) -> Result<Self> {
        self.replace(
            registry,
            expected_revision,
            launch.into(),
            epoch,
            ProcessReplacement::Reload(changes),
            &PinsOnly,
        )
        .await
    }

    fn revised(&self, changes: &[DefinitionRef]) -> Result<Box<[Arc<Declaration>]>> {
        if changes.is_empty() || changes.len() > self.declarations.len() {
            return Err(Error::Denied("select changed Process implementations"));
        }
        let mut expected = self.declarations.clone();
        let mut seen = std::collections::BTreeSet::new();
        for pin in changes {
            let Some(member) = expected
                .iter_mut()
                .find(|d| d.definition.role == pin.role && d.definition.id == pin.id)
            else {
                return Err(Error::Denied("unknown Process replacement"));
            };
            let old = &member.definition;
            if !pin.role.callable()
                || pin.role == Role::EventHandler
                || pin.owner != old.owner
                || pin.contract_version != old.contract_version
                || pin.revision == old.revision
                || !seen.insert((pin.role, &pin.id))
            {
                return Err(Error::Denied("invalid Process replacement pin"));
            }
            super::ComponentVersion::new(pin.revision.as_str(), pin.contract_version.get())?;
            Arc::make_mut(member).definition.revision = pin.revision.clone();
        }
        Ok(expected)
    }

    /// Check all original owners before launch. After async describe, reacquire
    /// the complete idle fence and hold it through the single registry update.
    pub async fn replace(
        &self,
        registry: &mut ExtensionRegistry,
        expected_revision: u64,
        launch: ProcessLaunch<'_>,
        epoch: Option<NonZeroU64>,
        operation: ProcessReplacement<'_>,
        work: &impl ProcessWorkOwner,
    ) -> Result<Self> {
        work.with_idle_work(|| Ok(()))?;
        let launch = match (&self.domain, launch.resource_domain()) {
            (Some(old), Some(next)) if old != next => {
                return Err(Error::Denied("cannot replace extension resource domain"))
            }
            (Some(domain), None) => ProcessLaunch::Scoped(&launch, domain),
            _ => launch,
        };
        if self.sandboxed && !launch.sandboxed() {
            return Err(Error::Denied(
                "cannot replace a sandboxed extension on the host",
            ));
        }
        match (self.epoch, epoch) {
            (None, None) => (),
            (Some(old), Some(new)) if new > old => (),
            _ => {
                return Err(Error::Denied(
                    "replacement requires a fresh epoch exactly when Tools are installed",
                ))
            }
        }
        self.preflight(registry, expected_revision, Some(&operation))?;
        let (pin, live, revised) = if let ProcessReplacement::Reload(changes) = operation {
            (
                PackagePin::Reload(&self.revision),
                Some(self.live_peer()?),
                Some(self.revised(changes)?),
            )
        } else {
            if !self.retired()? {
                return Err(Error::Conflict("selected callback process has not retired"));
            }
            (PackagePin::Restart(&self.revision), None, None)
        };
        let contract = revised.as_deref().unwrap_or(&self.declarations);
        let owner = &self.declarations[0].definition.owner;
        let (extension, callbacks) = prepare_callbacks(
            registry,
            expected_revision,
            launch,
            Some(owner),
            pin,
            contract.iter().map(Arc::as_ref),
            |declarations| {
                // Describe already matched every selected declaration.
                if declarations.len() != self.declarations.len() {
                    return Err(Error::Denied("unexpected additional Process definitions"));
                }
                Ok(())
            },
        )
        .await?;
        // Both peers outlive the host fence, even on a rejected publication.
        let _candidate = callbacks[0].client.clone();
        work.with_idle_work(|| {
            Self::publish(
                Offer {
                    extension,
                    callbacks,
                    epoch,
                },
                Target::Replace {
                    registry,
                    original: self,
                    live: live.as_deref(),
                },
                expected_revision,
                #[cfg(feature = "native-ui")]
                self.status()
                    .map(|key| (key.name().id.as_str(), key.slot())),
            )
        })
    }
}
