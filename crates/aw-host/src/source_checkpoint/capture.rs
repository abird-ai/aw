//! Captured Git versions and their retention use the original Store owners.
//! These are blocking trusted-host operations, not Agent admission or RPCs.
use super::Publication;
use aw_agent_core::{
    Error, NamedPreparedSource, PreparedSourceSet, PrincipalId, RecoveryInspection, Result,
    SourceAnchor, SourceDriverHandle, SourceDriverRegistryReader, SourceOperationKind,
    SourcePublicationProof, SourceSet,
};
use aw_git::source_driver::{GitSourceAnchor, GitSourceDriver, GitSourceLocation};
use aw_store::{
    CheckpointCaptureRequest, CheckpointCaptureSelection, CheckpointSnapshot,
    InspectedCheckpointCapture, SessionStore, VersionedSourceBinding,
};

/// The independent live authority owner guarantees exact source disclosure,
/// checkout quiescence, Git administration and retention (including external
/// aliases, other Stores and live dependencies) for the authorized effect
/// through settlement. Scratch recovery also requires the original reserved
/// Git artifact namespace to have remained protected, with no surviving
/// writer or unaccounted alias. Locations are immutable in canonical source-name
/// order. Neither the Store barrier nor a directory pin provides this guarantee.
pub trait GitSourceFence {
    fn locations(&self) -> &[GitSourceLocation];
}

fn require_binding_locations(
    bindings: &[VersionedSourceBinding],
    locations: &[GitSourceLocation],
) -> Result<()> {
    if bindings.len() != locations.len()
        || bindings
            .iter()
            .zip(locations)
            .any(|(binding, location)| binding.binding.name != location.name)
    {
        return Err(Error::Denied(
            "Git approval must cover every selected binding",
        ));
    }
    Ok(())
}

fn plan(
    driver: &GitSourceDriver,
    bindings: &[VersionedSourceBinding],
    fence: &impl GitSourceFence,
    checkpoint: &str,
) -> Result<PreparedSourceSet> {
    let locations = fence.locations();
    require_binding_locations(bindings, locations)?;
    let sources = bindings
        .iter()
        .zip(locations)
        .map(|(binding, location)| {
            Ok(NamedPreparedSource {
                name: binding.binding.name.clone(),
                prepared: driver.plan_capture_approved(
                    location,
                    &binding.binding,
                    checkpoint,
                    checkpoint,
                )?,
            })
        })
        .collect::<Result<_>>()?;
    Ok(PreparedSourceSet {
        prepare_id: checkpoint.to_owned(),
        operation: SourceOperationKind::Capture,
        sources,
    })
}

fn require_preparation(
    driver: &GitSourceDriver,
    bindings: &[VersionedSourceBinding],
    sources: &PreparedSourceSet,
    fence: &impl GitSourceFence,
) -> Result<()> {
    let locations = fence.locations();
    require_binding_locations(bindings, locations)?;
    if bindings.len() != sources.sources.len() {
        return Err(Error::Conflict(
            "Git capture preparation differs from selected bindings",
        ));
    }
    for ((binding, source), location) in bindings.iter().zip(&sources.sources).zip(locations) {
        if source.name != binding.binding.name {
            return Err(Error::Conflict(
                "Git capture preparation names another source",
            ));
        }
        driver.verify_capture_location(
            location,
            &binding.binding,
            &sources.prepare_id,
            &source.prepared,
        )?;
    }
    Ok(())
}

fn inspect(
    driver: &GitSourceDriver,
    bindings: &[VersionedSourceBinding],
    sources: &PreparedSourceSet,
    fence: &impl GitSourceFence,
) -> Result<Vec<RecoveryInspection<SourceAnchor>>> {
    require_preparation(driver, bindings, sources, fence)?;
    sources
        .sources
        .iter()
        .map(|source| match driver.inspect_capture(&source.prepared)? {
            RecoveryInspection::Completed { result, evidence } => {
                RecoveryInspection::completed((&result).try_into()?, evidence)
            }
            RecoveryInspection::NotStarted => Ok(RecoveryInspection::NotStarted),
            RecoveryInspection::Unknown => Ok(RecoveryInspection::Unknown),
        })
        .collect()
}

/// One registered Git implementation, using the original checkpoint owner.
pub struct GitCheckpointCaptureHost<'a> {
    store: &'a SessionStore,
    driver: &'a SourceDriverHandle<GitSourceDriver>,
}

impl<'a> GitCheckpointCaptureHost<'a> {
    pub fn new(store: &'a SessionStore, driver: &'a SourceDriverHandle<GitSourceDriver>) -> Self {
        Self { store, driver }
    }

    /// New source-bearing capture or exact Applied replay. History-only and
    /// empty Auto remain the existing metadata-only Store constructors.
    pub fn capture<F: GitSourceFence>(
        &self,
        actor: &PrincipalId,
        reference: &str,
        selection: CheckpointCaptureSelection,
        note: Option<&str>,
        request_id: &str,
        authorize: impl FnOnce(&[VersionedSourceBinding]) -> Result<F>,
    ) -> Result<CheckpointSnapshot> {
        if let Some(result) = self.store.checkpoint_replay_capture(
            actor,
            reference,
            selection.clone(),
            note,
            request_id,
        )? {
            return Ok(result);
        }
        self.capture_new(
            actor,
            None,
            CheckpointCaptureRequest {
                reference,
                selection,
                note,
            },
            request_id,
            |_, bindings| authorize(bindings),
        )
    }

    /// After literal replay preflight. A concurrent claim refuses before
    /// planning. The authorization owner sees the exact Store-resolved Agent.
    pub fn capture_new<'p, F: GitSourceFence>(
        &self,
        actor: impl Into<aw_store::SourceCaller<'p>>,
        scope: Option<aw_store::CheckpointCreateScope<'_>>,
        request: CheckpointCaptureRequest<'_>,
        request_id: &str,
        authorize: impl FnOnce(&str, &[VersionedSourceBinding]) -> Result<F>,
    ) -> Result<CheckpointSnapshot> {
        let driver = self.store.source_driver(self.driver)?;
        let mut fence = None;
        let prepared = self.store.checkpoint_prepare_capture_for(
            actor,
            scope,
            request,
            request_id,
            |agent, checkpoint, bindings| {
                let approval = authorize(agent, bindings)?;
                let sources = plan(&driver, bindings, &approval, checkpoint)?;
                fence = Some(approval);
                Ok(sources)
            },
        )?;
        let fence = fence.expect("successful preparation called planner");
        let executed = (|| {
            prepared.revalidate()?;
            require_preparation(&driver, prepared.bindings(), prepared.sources(), &fence)?;
            for source in &prepared.sources().sources {
                driver.execute_capture(&source.prepared)?;
            }
            Ok(())
        })();
        if let Err(error) = executed {
            prepared.mark_unknown()?;
            return Err(error);
        }
        let inspected = prepared.inspect(|registry, bindings, sources| {
            let driver = registry.get(self.driver)?;
            inspect(&driver, bindings, sources, &fence)
        })?;
        self.publish(inspected, &fence)
    }

    /// Reauthorize and inspect the original operation. No new planning,
    /// retention creation or retry of the external effect.
    pub fn resume<F: GitSourceFence>(
        &self,
        actor: &PrincipalId,
        request_id: &str,
        authorize: impl FnOnce(&[VersionedSourceBinding], &PreparedSourceSet) -> Result<F>,
    ) -> Result<CheckpointSnapshot> {
        self.resume_in(actor, request_id, None, authorize)
    }

    /// Explicit recovery of the original complete semantic request. Never
    /// inspect a different Agent's receipt through a shared source layout.
    pub fn resume_exact<F: GitSourceFence>(
        &self,
        actor: &PrincipalId,
        request: &CheckpointCaptureRequest<'_>,
        request_id: &str,
        authorize: impl FnOnce(&[VersionedSourceBinding], &PreparedSourceSet) -> Result<F>,
    ) -> Result<CheckpointSnapshot> {
        self.resume_in(actor, request_id, Some(request), authorize)
    }

    fn resume_in<F: GitSourceFence>(
        &self,
        actor: &PrincipalId,
        request_id: &str,
        request: Option<&CheckpointCaptureRequest<'_>>,
        authorize: impl FnOnce(&[VersionedSourceBinding], &PreparedSourceSet) -> Result<F>,
    ) -> Result<CheckpointSnapshot> {
        let mut fence = None;
        let inspector = |registry: &aw_agent_core::SourceDriverRegistryReader,
                         bindings: &[VersionedSourceBinding],
                         sources: &PreparedSourceSet| {
            fence = Some(authorize(bindings, sources)?);
            let driver = registry.get(self.driver)?;
            inspect(
                &driver,
                bindings,
                sources,
                fence.as_ref().expect("approved"),
            )
        };
        let inspected = match request {
            Some(request) => self
                .store
                .checkpoint_inspect_capture_exact(actor, request, request_id, inspector),
            None => self
                .store
                .checkpoint_inspect_capture(actor, request_id, inspector),
        }?;
        self.publish(
            inspected,
            &fence.expect("successful inspection called inspector"),
        )
    }

    fn publish<F: GitSourceFence>(
        &self,
        inspected: InspectedCheckpointCapture<'_>,
        fence: &F,
    ) -> Result<CheckpointSnapshot> {
        inspected.publish(|registry, bindings, sources, set, evidence| {
            let driver = registry.get(self.driver)?;
            require_preparation(&driver, bindings, sources, fence)?;
            sources
                .sources
                .iter()
                .zip(&set.anchors)
                .zip(evidence)
                .map(|((source, anchor), evidence)| {
                    driver.revalidate_capture(
                        &source.prepared,
                        &GitSourceAnchor::try_from(anchor)?,
                    )?;
                    // Content identity is immutable; retention and current
                    // external authorization are not. Borrow the actual fence.
                    Ok(SourcePublicationProof::Held(Publication {
                        _fence: fence,
                        evidence: evidence.clone(),
                    }))
                })
                .collect()
        })
    }

    pub fn abandon<F: GitSourceFence>(
        &self,
        actor: &PrincipalId,
        request_id: &str,
        authorize: impl FnOnce(&[VersionedSourceBinding], &PreparedSourceSet) -> Result<F>,
    ) -> Result<()> {
        abandon_capture_with(
            self.store,
            actor,
            request_id,
            None,
            |registry| registry.get(self.driver),
            authorize,
        )
    }

    /// Logical retirement remains the Store's checkpoint_delete. Release
    /// only exact retired refs, with independently approved repository
    /// identities and all dependencies fenced through Store settlement.
    /// A terminal replay needs no provider or filesystem access.
    pub fn reconcile_retired<F: GitSourceFence>(
        &self,
        actor: &PrincipalId,
        checkpoint: &str,
        authorize: impl FnOnce(&SourceSet) -> Result<F>,
    ) -> Result<()> {
        reconcile_retired_with(
            self.store.checkpoint_retention(actor, checkpoint, None)?,
            |store| store.source_driver(self.driver),
            authorize,
        )
    }
}

/// Exact unpublished capture cleanup. Resolve the current registered Git
/// driver and acquire physical authority only for unresolved custody.
pub fn abandon_git_capture_exact<F: GitSourceFence>(
    store: &SessionStore,
    actor: &PrincipalId,
    request: &CheckpointCaptureRequest<'_>,
    request_id: &str,
    authorize: impl FnOnce(&[VersionedSourceBinding], &PreparedSourceSet) -> Result<F>,
) -> Result<()> {
    abandon_capture_with(
        store,
        actor,
        request_id,
        Some(request),
        |registry| {
            let handle =
                registry.handle::<GitSourceDriver>(&aw_agent_core::DriverKey::builtin("git")?)?;
            registry.get(&handle)
        },
        authorize,
    )
}

fn abandon_capture_with<F: GitSourceFence>(
    store: &SessionStore,
    actor: &PrincipalId,
    request_id: &str,
    request: Option<&CheckpointCaptureRequest<'_>>,
    resolve: impl FnOnce(&SourceDriverRegistryReader) -> Result<std::sync::Arc<GitSourceDriver>>,
    authorize: impl FnOnce(&[VersionedSourceBinding], &PreparedSourceSet) -> Result<F>,
) -> Result<()> {
    // Keep physical authority through Unknown settlement even if one
    // cleanup effect fails after an earlier source was released.
    let mut fence = None;
    let reconcile = |registry: &SourceDriverRegistryReader,
                     bindings: &[VersionedSourceBinding],
                     sources: &PreparedSourceSet| {
        fence = Some(authorize(bindings, sources)?);
        let driver = resolve(registry)?;
        require_preparation(
            &driver,
            bindings,
            sources,
            fence.as_ref().expect("approved"),
        )?;
        for source in &sources.sources {
            driver.release_prepared_capture(&source.prepared)?;
        }
        Ok(())
    };
    match request {
        Some(request) => {
            store.checkpoint_abandon_capture_exact(actor, request, request_id, reconcile)
        }
        None => store.checkpoint_abandon_capture(actor, request_id, reconcile),
    }
}

/// Trusted maintenance without activating the source Agent. Resolve the
/// installed Git definition only if the original retained set still exists.
/// The authority callback is never run for an already settled retirement.
pub fn reconcile_retired_git<F: GitSourceFence>(
    store: &SessionStore,
    actor: &PrincipalId,
    checkpoint: &str,
    authorize: impl FnOnce(&SourceSet) -> Result<F>,
) -> Result<()> {
    reconcile_preflighted_git(
        store.checkpoint_retention(actor, checkpoint, None)?,
        authorize,
    )
}

/// Continue an exact Store preflight across independent host policy lookup.
pub fn reconcile_preflighted_git<F: GitSourceFence>(
    retention: aw_store::CheckpointRetention<'_>,
    authorize: impl FnOnce(&SourceSet) -> Result<F>,
) -> Result<()> {
    reconcile_retired_with(
        retention,
        |store| {
            let handle = store.source_driver_handle::<GitSourceDriver>(
                &aw_agent_core::DriverKey::builtin("git")?,
            )?;
            store.source_driver(&handle)
        },
        authorize,
    )
}

fn reconcile_retired_with<F: GitSourceFence>(
    retention: aw_store::CheckpointRetention<'_>,
    resolve: impl FnOnce(&SessionStore) -> Result<std::sync::Arc<GitSourceDriver>>,
    authorize: impl FnOnce(&SourceSet) -> Result<F>,
) -> Result<()> {
    retention.reconcile(
        |store, set| {
            let fence = authorize(set)?;
            let locations = fence.locations();
            if locations.len() != set.anchors.len()
                || locations
                    .iter()
                    .zip(&set.anchors)
                    .any(|(location, anchor)| location.name != anchor.name)
            {
                return Err(Error::Denied(
                    "Git retention approval must cover every retired anchor",
                ));
            }
            let driver = resolve(store)?;
            let anchors = set
                .anchors
                .iter()
                .map(GitSourceAnchor::try_from)
                .collect::<Result<Vec<_>>>()?;
            // Pin every exact authorized backing before claiming cleanup.
            // The returned fence owns the independent physical policy;
            // these Repository pins are only observations.
            let repos = anchors
                .iter()
                .zip(locations)
                .map(|(anchor, location)| driver.pin_anchor_location(location, anchor))
                .collect::<Result<Vec<_>>>()?;
            Ok((fence, driver, anchors, repos))
        },
        |_, (_fence, driver, anchors, repos)| {
            for (anchor, repo) in anchors.iter().zip(repos) {
                driver.release_retired_anchor_pinned(repo, anchor)?;
            }
            Ok(())
        },
    )
}
