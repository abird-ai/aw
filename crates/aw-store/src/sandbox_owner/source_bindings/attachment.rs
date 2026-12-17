//! Attach one retained version to an existing managed Sandbox.
//! Same Project receipt, source coordinator and binding publication owner.
use super::{
    insert_at_revision, next_source_rev, publish_source_change_in,
    release::{observe_managed_in, release_event_id, ManagedMutation},
    remove_binding_in, retained_in, SourceChange, VersionedSourceBinding,
};
use crate::{
    construction_receipt::{
        self, ConstructionCandidate, ConstructionOperation, ConstructionPreparation,
        PreparationState, SourceInvocation, SourceRecovery,
    },
    db, id, sandbox_owner,
    source_barrier::{require_unleased_layout_in, LayoutReservation},
    store_scope::StoreScope,
    Error, PrincipalId, Result, SandboxLifecycle, SandboxSnapshot, SessionStore,
    SourceMutationBarrier, SourceMutationSet, StoreMode,
};
use aw_agent_core::{
    validate_source_set_hard_limit, ExternalEvidence, NamedPreparedSource, PreparedSourceOperation,
    PreparedSourceSet, RecoveryInspection, SourceAnchor, SourceBinding, SourceBindingSelection,
    SourceCoverage, SourceDriverRegistryReader, SourceName, SourceOperationKind,
    SourcePublicationFence, SourcePublicationProof, SourceSet,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AttachmentBoundary {
    pub(crate) project_ref: String,
    expected_rev: u64,
    writer_epoch: u64,
    layout_digest: String,
    bindings: Vec<VersionedSourceBinding>,
    baseline: SourceSet,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    replace: bool,
    // Older first-source receipts reconstruct their original raw path keys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    layout_reservation: Option<LayoutReservation>,
}

impl AttachmentBoundary {
    pub(crate) fn anchor(&self) -> &SourceAnchor {
        &self.baseline.anchors[0]
    }

    pub(crate) fn validate(
        &self,
        sandbox: &str,
        sources: Option<&PreparedSourceSet>,
    ) -> Result<()> {
        let key = sandbox_owner::parse_sandbox_ref(sandbox)?;
        if key.canonical() != sandbox
            || key.project.canonical() != self.project_ref
            || self.expected_rev == 0
            || self.writer_epoch == 0
            || self.layout_digest.len() != 64
            || !self
                .layout_digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || self.baseline.anchors.len() != 1
            || self.baseline.coverage != SourceCoverage::Selected
        {
            return Err(Error::Storage("invalid Sandbox attachment boundary"));
        }
        if let Some(reservation) = &self.layout_reservation {
            if !self.bindings.is_empty() {
                return Err(Error::Storage(
                    "only first-source attachment reserves the layout",
                ));
            }
            reservation.validate()?;
        }
        next_source_rev(self.expected_rev)?;
        self.baseline.validate()?;
        validate_source_set_hard_limit(self.bindings.len() + usize::from(!self.replace))?;
        if self
            .bindings
            .iter()
            .any(|binding| binding.binding.name == self.anchor().name)
            != self.replace
        {
            return Err(Error::Conflict(
                "materialization selection differs from old named bindings",
            ));
        }
        for binding in &self.bindings {
            binding.validate()?;
            if binding.binding_rev > self.expected_rev {
                return Err(Error::Conflict("materialization binding revision changed"));
            }
        }
        if self
            .bindings
            .windows(2)
            .any(|pair| pair[0].binding.name.as_str() >= pair[1].binding.name.as_str())
        {
            return Err(Error::Storage("invalid attachment source ordering"));
        }
        construction_receipt::require_matching_sources(
            &self.baseline,
            sources.ok_or(Error::Storage("attachment has no original descriptor"))?,
        )
    }

    pub(crate) fn authorize(
        &self,
        c: &Connection,
        actor: &PrincipalId,
        sandbox: &str,
    ) -> Result<()> {
        let key = sandbox_owner::parse_sandbox_ref(sandbox)?;
        if key.project.canonical() != self.project_ref {
            return Err(Error::Conflict("attachment Project changed"));
        }
        sandbox_owner::authorize_project(c, actor, &key.project, true)
    }

    pub(crate) fn require_compatible(&self, registry: &SourceDriverRegistryReader) -> Result<()> {
        registry.resolve(&self.anchor().pin()?)?;
        for binding in &self.bindings {
            registry.validate_retained(aw_agent_core::RetainedSourceArtifact::Binding(
                &binding.binding,
            ))?;
        }
        Ok(())
    }

    fn require_publishable(&self, store: &SessionStore, writer_epoch: u64) -> Result<()> {
        crate::workspace_writer::require_epoch(writer_epoch, self.writer_epoch)?;
        store
            .source_set_limit()
            .admit(self.bindings.len() + usize::from(!self.replace))
    }

    // Check the original layout, not a fresh setter: its own source and
    // first-layout reservations must remain held during recovery.
    fn preflight_recovery_in(
        &self,
        store: &SessionStore,
        c: &Connection,
        actor: &PrincipalId,
        sandbox: &str,
    ) -> Result<()> {
        let current = observe_managed_in(store, c, actor, sandbox, Some(self.expected_rev))?;
        self.require_publishable(store, current.writer_epoch)?;
        self.require_layout(&current.snapshot, &current.bindings)
    }

    pub(crate) fn unpublished_in(&self, c: &Connection, sandbox: &str) -> Result<SandboxSnapshot> {
        let (snapshot, bindings) = retained_in(c, sandbox)?;
        self.require_layout(&snapshot, &bindings)?;
        Ok(snapshot)
    }

    fn require_layout(
        &self,
        snapshot: &SandboxSnapshot,
        bindings: &[VersionedSourceBinding],
    ) -> Result<()> {
        if snapshot.lifecycle != SandboxLifecycle::Open
            || snapshot.rev != self.expected_rev
            || snapshot.project_ref != self.project_ref
            || snapshot.layout_digest != self.layout_digest
            || bindings != self.bindings
        {
            return Err(Error::Conflict("unpublished attachment layout changed"));
        }
        Ok(())
    }

    pub(crate) fn require_published_in(
        &self,
        c: &Connection,
        sandbox: &str,
        prepare_id: &str,
    ) -> Result<()> {
        let (snapshot, bindings) = retained_in(c, sandbox)?;
        let rev = next_source_rev(self.expected_rev)?;
        if snapshot.rev != rev
            || snapshot.lifecycle != SandboxLifecycle::Open
            || snapshot.layout_digest != self.layout_digest
            || snapshot.project_ref != self.project_ref
            || bindings.len() != self.bindings.len() + usize::from(!self.replace)
            || !bindings.iter().any(|binding| {
                binding.binding_rev == rev
                    && self.anchor().selection() == binding.binding.selection()
            })
            || !bindings
                .iter()
                .filter(|binding| binding.binding.name != self.anchor().name)
                .eq(self
                    .bindings
                    .iter()
                    .filter(|binding| binding.binding.name != self.anchor().name))
            || attached_id_in(c, sandbox, &self.anchor().name, rev)?.as_deref() != Some(prepare_id)
        {
            return Err(Error::Conflict(
                "attachment did not publish its exact candidate",
            ));
        }
        Ok(())
    }

    // The incoming descriptor alone omits the outgoing and sibling drivers.
    pub(crate) fn independent_mutation_in(
        &self,
        c: &Connection,
        sandbox: &str,
        driver: &aw_agent_core::DriverKey,
    ) -> Result<Option<SourceMutationSet>> {
        if self.bindings.iter().any(|b| &b.binding.driver == driver)
            || &self.anchor().driver == driver
        {
            return Ok(None);
        }
        self.mutation_set(&self.unpublished_in(c, sandbox)?)
            .map(Some)
    }

    fn mutation_set(&self, snapshot: &SandboxSnapshot) -> Result<SourceMutationSet> {
        let set = attachment_source_set(&self.bindings, self.anchor())?;
        let Some((root, cwd)) = first_layout_paths(snapshot, &self.bindings)? else {
            return Ok(set);
        };
        match &self.layout_reservation {
            Some(layout) if layout.matches_paths(root, cwd) => {
                Ok(set.with_layout_reservation(Some(layout)))
            }
            Some(_) => Err(Error::Storage("attachment layout reservation changed")),
            None => Ok(set.with_layout(root, cwd)),
        }
    }
}

impl ManagedMutation {
    // Only retained scopes are known before independent policy selects an
    // incoming version. Never probe a request-supplied origin for leases.
    fn preflight_attachment(
        &self,
        store: &SessionStore,
        c: &Connection,
        replace: bool,
    ) -> Result<()> {
        if replace && self.bindings.is_empty() {
            return Err(Error::Conflict("replacement requires a retained source"));
        }
        store
            .source_set_limit()
            .admit(self.bindings.len() + usize::from(!replace))?;
        self.require_unleased_first_layout_in(c)?;
        self.source_set()?.require_unleased_in(c)
    }

    fn require_unleased_first_layout_in(&self, c: &Connection) -> Result<()> {
        if let Some((root, cwd)) = first_layout_paths(&self.snapshot, &self.bindings)? {
            require_unleased_layout_in(c, root, cwd)?;
        }
        Ok(())
    }
}

fn attachment_source_set(
    bindings: &[VersionedSourceBinding],
    anchor: &SourceAnchor,
) -> Result<SourceMutationSet> {
    SourceMutationSet::with_incoming_anchor(bindings.iter().map(|b| &b.binding), anchor)
}

fn first_layout_paths<'a>(
    snapshot: &'a SandboxSnapshot,
    bindings: &[VersionedSourceBinding],
) -> Result<Option<(&'a str, &'a str)>> {
    if !bindings.is_empty() {
        return Ok(None);
    }
    let (root, cwd) = snapshot.layout_paths()?;
    if sandbox_owner::layout_digest(cwd, root) != snapshot.layout_digest {
        return Err(Error::Conflict(
            "attachment paths differ from retained layout",
        ));
    }
    Ok(Some((root, cwd)))
}

/// Managed attachment history remains an ownership fact after the last
/// binding is released. No metadata-only mutation may discard custody.
pub(super) fn has_attachment_in(c: &Connection, sandbox: &str) -> Result<bool> {
    db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM commit_log WHERE entity_type='sandbox' AND entity_id=?1
         AND kind='sandbox.sources.changed' AND json_type(payload_json,'$.materialization_prepare_id')='text')",
        [sandbox], |row| row.get(0),
    ))
}

fn attachment_event_id(sandbox: &str, name: &SourceName, rev: u64) -> Result<String> {
    let identity = crate::json(&(sandbox, name, rev))?;
    let mut hash = Sha256::new();
    hash.update(b"aw-sandbox-source-attachment-v1\0");
    hash.update(identity.as_bytes());
    Ok(format!("sbx-attach:{:x}", hash.finalize()))
}

fn attached_id_in(
    c: &Connection,
    sandbox: &str,
    name: &SourceName,
    rev: u64,
) -> Result<Option<String>> {
    db(c.query_row(
        "SELECT json_extract(payload_json,'$.materialization_prepare_id') FROM commit_log
         WHERE event_id=?1 AND kind='sandbox.sources.changed' AND entity_type='sandbox' AND entity_id=?2
           AND json_extract(payload_json,'$.source_name')=?3 AND json_extract(payload_json,'$.rev')=?4",
        params![attachment_event_id(sandbox, name, rev)?, sandbox, name.as_str(), rev],
        |row| row.get(0),
    ).optional())
}

/// Resolve a later binding's exact original Applied descriptor via the
/// existing changed fact and unique Prepared index, not its current path.
pub(super) fn attached_preparation_in(
    c: &Connection,
    sandbox: &str,
    binding: &VersionedSourceBinding,
) -> Result<NamedPreparedSource> {
    let prepare_id = attached_id_in(c, sandbox, &binding.binding.name, binding.binding_rev)?
        .ok_or(Error::Conflict(
            "binding has no managed attachment provenance",
        ))?;
    let receipt = construction_receipt::source_claim_by_id_in(c, &prepare_id)?;
    let ConstructionCandidate::SandboxAttachment {
        sandbox: original,
        boundary,
        ..
    } = &receipt.candidate
    else {
        return Err(Error::Storage("attachment provenance is not an attachment"));
    };
    if receipt.operation != ConstructionOperation::SandboxSourceAttach
        || receipt.state != PreparationState::Applied
        || original != sandbox
        || receipt.result_ref.as_deref() != Some(sandbox)
        || next_source_rev(boundary.expected_rev)? != binding.binding_rev
        || boundary.anchor().selection() != binding.binding.selection()
    {
        return Err(Error::Conflict(
            "binding differs from original Applied attachment",
        ));
    }
    let sources = receipt
        .sources
        .ok_or(Error::Storage("attachment descriptor missing"))?;
    sources
        .sources
        .into_iter()
        .next()
        .ok_or(Error::Storage("attachment descriptor missing"))
}

/// Read-only trusted input to the independent physical authority owner.
/// Old sources are retained; the one incoming source is not yet published.
pub struct SandboxAttachment {
    layout: ManagedMutation,
    baseline: SourceSet,
}

impl SandboxAttachment {
    pub fn snapshot(&self) -> &SandboxSnapshot {
        &self.layout.snapshot
    }
    pub fn bindings(&self) -> &[VersionedSourceBinding] {
        &self.layout.bindings
    }
    pub fn preparations(&self) -> &[NamedPreparedSource] {
        &self.layout.preparations
    }
    pub fn anchor(&self) -> &SourceAnchor {
        &self.baseline.anchors[0]
    }

    /// The original selected binding and exact Applied descriptor for a
    /// replacement; absent for an attachment. Neither grants disposal.
    pub fn replaced(&self) -> Option<(&VersionedSourceBinding, &NamedPreparedSource)> {
        self.layout
            .bindings
            .iter()
            .zip(&self.layout.preparations)
            .find(|(binding, _)| binding.binding.name == self.anchor().name)
    }
}

fn fingerprint(sandbox: &str, rev: u64, anchor: &SourceAnchor, replace: bool) -> Result<String> {
    let mut hash = Sha256::new();
    hash.update(if replace {
        b"aw-sandbox-replace-version-v1\0".as_slice()
    } else {
        b"aw-sandbox-attach-version-v1\0".as_slice()
    });
    serde_json::to_writer(&mut hash, &(sandbox, rev, anchor))
        .map_err(|_| Error::Storage("cannot encode attachment fingerprint"))?;
    Ok(format!("{:x}", hash.finalize()))
}

/// Offline operation before private policy supplies the original CAS and anchor.
#[derive(Clone, Copy)]
pub enum SandboxAttachmentIntent {
    Fresh,
    Recover,
    Abandon,
}

enum AttachmentSelection<'a> {
    Approved {
        anchor: &'a SourceAnchor,
        replace: bool,
    },
    Binding(SourceBindingSelection<'a>),
}

/// Exact semantic identity for explicit inspection/abandonment. Unlike
/// a fresh Project baseline, the incoming anchor and revision are request
/// inputs, not a later host-selected configuration.
#[derive(Clone, Copy)]
pub struct SandboxMaterializationRequest<'a> {
    pub expected_rev: u64,
    pub anchor: &'a SourceAnchor,
    pub replace: bool,
}

impl SandboxMaterializationRequest<'_> {
    fn require_original(self, sandbox: &str, receipt: &ConstructionPreparation) -> Result<()> {
        if receipt.fingerprint
            != fingerprint(sandbox, self.expected_rev, self.anchor, self.replace)?
        {
            return Err(Error::Conflict("attachment request differs from original"));
        }
        Ok(())
    }
}

fn owner(store: &SessionStore) -> Result<()> {
    if store.inner.mode != StoreMode::OwnerLock {
        return Err(Error::Denied(
            "effectful attachment requires exclusive Store owner",
        ));
    }
    Ok(())
}

fn prior(
    c: &Connection,
    actor: &PrincipalId,
    sandbox: &str,
    request_id: &str,
) -> Result<(String, Option<ConstructionPreparation>)> {
    let key = sandbox_owner::parse_sandbox_ref(sandbox)?;
    if key.canonical() != sandbox {
        return Err(Error::Denied("attachment requires canonical Sandbox"));
    }
    let super::Setter {
        creator,
        attachment: receipt,
        removal,
        ..
    } = super::setter_in(c, actor, request_id)?;
    if removal.is_some() {
        return Err(Error::Conflict("source setter ID used for removal"));
    }
    if let Some(receipt) = &receipt {
        if !matches!(&receipt.candidate, ConstructionCandidate::SandboxAttachment { sandbox: original, .. } if original == sandbox)
        {
            return Err(Error::Conflict(
                "attachment request belongs to another Sandbox",
            ));
        }
    }
    sandbox_owner::construction::authorize_request(c, &creator, &key.project, receipt.as_ref())?;
    Ok((creator, receipt))
}

fn new_request(
    c: &Connection,
    actor: &PrincipalId,
    sandbox: &str,
    request_id: &str,
) -> Result<String> {
    let (creator, receipt) = prior(c, actor, sandbox, request_id)?;
    if receipt.is_some() {
        return Err(Error::Conflict(
            "attachment already claimed; replay or inspect",
        ));
    }
    Ok(creator)
}

#[must_use = "retain original attachment custody through publication or reconciliation"]
pub struct PreparedSandboxAttachment<'a> {
    store: &'a SessionStore,
    actor: PrincipalId,
    receipt: ConstructionPreparation,
    barrier: SourceMutationBarrier,
    observation: SandboxAttachment,
}

impl<'a> PreparedSandboxAttachment<'a> {
    fn boundary(&self) -> &AttachmentBoundary {
        match &self.receipt.candidate {
            ConstructionCandidate::SandboxAttachment { boundary, .. } => boundary,
            _ => unreachable!("validated attachment"),
        }
    }
    pub fn observation(&self) -> &SandboxAttachment {
        &self.observation
    }
    pub fn source(&self) -> &PreparedSourceOperation {
        &self
            .receipt
            .sources
            .as_ref()
            .expect("validated attachment")
            .sources[0]
            .prepared
    }

    fn require_current_in(
        &self,
        tx: &Transaction<'_>,
        publication: bool,
    ) -> Result<SourceDriverRegistryReader> {
        construction_receipt::require_unpublished_sources_in(
            tx,
            &self.actor,
            &self.receipt,
            &self.barrier,
        )?;
        let boundary = self.boundary();
        let sandbox = &self.observation.snapshot().canonical_ref;
        let current = observe_managed_in(
            self.store,
            tx,
            &self.actor,
            sandbox,
            Some(boundary.expected_rev),
        )?;
        if publication {
            boundary.require_publishable(self.store, current.writer_epoch)?;
        }
        if current != self.observation.layout {
            return Err(Error::Conflict(
                "attachment authority or retained layout changed",
            ));
        }
        let registry = self.store.inner.source_drivers.reader()?;
        boundary.require_compatible(&registry)?;
        self.receipt.require_compatible(&registry, None)?;
        Ok(registry)
    }

    fn inspection_registry(&self, publication: bool) -> Result<SourceDriverRegistryReader> {
        let mut connection = self.store.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let registry = self.require_current_in(&tx, publication)?;
        db(tx.commit())?;
        Ok(registry)
    }

    pub fn revalidate(&self) -> Result<()> {
        self.inspection_registry(true).map(|_| ())
    }

    pub fn mark_unknown(self) -> Result<()> {
        construction_receipt::mark_sources_unknown(
            self.store,
            &self.actor,
            &self.receipt,
            &self.barrier,
        )
    }

    pub fn inspect(
        self,
        inspect: impl FnOnce(
            &SourceDriverRegistryReader,
            &SandboxAttachment,
            &PreparedSourceOperation,
        ) -> Result<RecoveryInspection<SourceBinding>>,
    ) -> Result<InspectedSandboxAttachment<'a>> {
        let result = (|| {
            let registry = self.inspection_registry(false)?;
            let result = inspect(&registry, &self.observation, self.source())?;
            let (mut bindings, mut evidence) = construction_receipt::validate_inspected_bindings(
                &registry,
                &self.boundary().baseline,
                vec![result],
            )?;
            self.receipt
                .require_materializations(&self.inspection_registry(false)?, &bindings)?;
            Ok((
                bindings.pop().expect("one inspected binding"),
                evidence.pop().expect("one inspected proof"),
            ))
        })();
        match result {
            Ok((binding, evidence)) => Ok(InspectedSandboxAttachment {
                attach: self,
                binding,
                evidence,
            }),
            Err(error) => {
                self.mark_unknown()?;
                Err(error)
            }
        }
    }

    /// Reconcile the private candidate. For replacement, additionally
    /// prove the original published materialization is intact; an
    /// unresolved post-release gap cannot be rejected.
    pub fn abandon<F>(
        self,
        reconcile: impl FnOnce(
            &SourceDriverRegistryReader,
            &SandboxAttachment,
            &PreparedSourceOperation,
        ) -> Result<F>,
    ) -> Result<()> {
        construction_receipt::reconcile_unpublished_sources(
            self.store,
            &self.actor,
            &self.receipt,
            &self.barrier,
            || {
                let registry = self.inspection_registry(false)?;
                reconcile(&registry, &self.observation, self.source())
            },
        )
    }
}

#[must_use = "publish or reconcile original attachment"]
pub struct InspectedSandboxAttachment<'a> {
    attach: PreparedSandboxAttachment<'a>,
    binding: SourceBinding,
    evidence: ExternalEvidence,
}

impl InspectedSandboxAttachment<'_> {
    /// Verify the exact incoming materialization and, for replacement,
    /// positive release of the original descriptor. The returned live
    /// whole-set fence covers both through the one binding publication.
    pub fn publish<F: SourcePublicationFence>(
        self,
        verify: impl FnOnce(
            &SourceDriverRegistryReader,
            &SandboxAttachment,
            &PreparedSourceOperation,
            &SourceBinding,
            &ExternalEvidence,
        ) -> Result<SourcePublicationProof<F>>,
    ) -> Result<SandboxSnapshot> {
        let attach = &self.attach;
        let result = (|| {
            let registry = attach.inspection_registry(true)?;
            let proof = verify(
                &registry,
                &attach.observation,
                attach.source(),
                &self.binding,
                &self.evidence,
            )?;
            construction_receipt::publish_sources(
                attach.store,
                &attach.actor,
                &attach.receipt,
                &attach.barrier,
                std::slice::from_ref(&self.evidence),
                vec![proof],
                |tx| {
                    attach.require_current_in(tx, true)?;
                    let boundary = attach.boundary();
                    let sandbox = &attach.observation.snapshot().canonical_ref;
                    let rev = next_source_rev(boundary.expected_rev)?;
                    registry.validate_retained(aw_agent_core::RetainedSourceArtifact::Binding(
                        &self.binding,
                    ))?;
                    let released = if let Some((old, original)) = attach.observation.replaced() {
                        remove_binding_in(tx, sandbox, &old.binding.name, old.binding_rev)?;
                        Some(release_event_id(sandbox, original)?)
                    } else {
                        None
                    };
                    insert_at_revision(tx, sandbox, std::slice::from_ref(&self.binding), rev)?;
                    let event = attachment_event_id(sandbox, &self.binding.name, rev)?;
                    publish_source_change_in(
                        tx,
                        &attach.actor,
                        sandbox,
                        &self.binding.name,
                        boundary.expected_rev,
                        SourceChange::Attached {
                            event_id: &event,
                            prepare_id: attach.receipt.candidate.prepare_id(),
                            replaced_materialization: released.as_deref(),
                        },
                    )?;
                    Ok((
                        sandbox.clone(),
                        sandbox_owner::snapshot_with_sources(tx, sandbox)?,
                    ))
                },
            )
        })();
        match result {
            Ok(snapshot) => {
                attach.store.signal_event_wake();
                Ok(snapshot)
            }
            Err(error) => {
                self.attach.mark_unknown()?;
                Err(error)
            }
        }
    }
}

fn require_abandonable(state: Option<PreparationState>) -> Result<()> {
    match state {
        None => Err(Error::Denied("original attachment unavailable")),
        Some(PreparationState::Applied) => {
            Err(Error::Conflict("published attachment cannot be abandoned"))
        }
        Some(_) => Ok(()),
    }
}

fn rejected_attachment_in(c: &Connection, receipt: &ConstructionPreparation) -> Result<bool> {
    if receipt.state != PreparationState::Rejected {
        return Ok(false);
    }
    // The Rejected fact was committed only by fenced reconciliation.
    // Check immutable indexed custody, not the old Sandbox revision:
    // a later successful attachment may legitimately advance that rev.
    if construction_receipt::source_claim_by_id_in(c, receipt.candidate.prepare_id())? != *receipt {
        return Err(Error::Storage("original attachment claim changed"));
    }
    Ok(true)
}

impl SessionStore {
    /// Reject impossible offline requests before reading private policy.
    /// No replay result or custody: the caller must still match the approved
    /// revision, anchor and fingerprint in the original receipt owner.
    pub fn sandbox_preflight_attachment(
        &self,
        actor: &PrincipalId,
        sandbox: &str,
        request_id: &str,
        replace: bool,
        intent: SandboxAttachmentIntent,
    ) -> Result<()> {
        owner(self)?;
        self.read_agent_snapshot(|tx| {
            let (_, receipt) = prior(tx, actor, sandbox, request_id)?;
            let state = receipt.as_ref().map(|r| r.state);
            match intent {
                SandboxAttachmentIntent::Fresh => SourceInvocation::Fresh.require_state(state),
                SandboxAttachmentIntent::Recover => SourceInvocation::Recover.require_state(state),
                SandboxAttachmentIntent::Abandon => require_abandonable(state),
            }?;
            let Some(receipt) = receipt else {
                // No CAS until policy is read. Observe only; never submit this revision.
                return observe_managed_in(self, tx, actor, sandbox, None)?
                    .preflight_attachment(self, tx, replace);
            };
            let ConstructionCandidate::SandboxAttachment { boundary, .. } = &receipt.candidate
            else {
                return Err(Error::Storage("attachment boundary unavailable"));
            };
            if boundary.replace != replace {
                return Err(Error::Conflict("attachment request differs from original"));
            }
            // Terminal replay needs disclosure, not the old layout or writer.
            if receipt.state.unresolved() {
                if matches!(intent, SandboxAttachmentIntent::Recover) {
                    boundary.preflight_recovery_in(self, tx, actor, sandbox)?;
                } else {
                    // Cleanup needs today's writer, not the old admission cap.
                    boundary.authorize(tx, actor, sandbox)?;
                    boundary.unpublished_in(tx, sandbox)?;
                }
            }
            Ok(())
        })
    }

    pub fn sandbox_replay_attachment(
        &self,
        actor: &PrincipalId,
        sandbox: &str,
        expected_rev: u64,
        request_id: &str,
        anchor: &SourceAnchor,
    ) -> Result<Option<SandboxSnapshot>> {
        self.replay_materialization(
            actor.into(),
            sandbox,
            expected_rev,
            request_id,
            SourceInvocation::Fresh,
            AttachmentSelection::Approved {
                anchor,
                replace: false,
            },
        )
    }

    pub fn sandbox_replay_replacement(
        &self,
        actor: &PrincipalId,
        sandbox: &str,
        expected_rev: u64,
        request_id: &str,
        anchor: &SourceAnchor,
    ) -> Result<Option<SandboxSnapshot>> {
        self.replay_materialization(
            actor.into(),
            sandbox,
            expected_rev,
            request_id,
            SourceInvocation::Fresh,
            AttachmentSelection::Approved {
                anchor,
                replace: true,
            },
        )
    }

    /// Host sources.set selects a binding, not the private retained version
    /// or attach/replace mode. Replay resolves both from the original claim.
    /// A miss checks the requested layout before the host reads private policy.
    pub fn sandbox_replay_source_binding<'p>(
        &self,
        actor: impl Into<crate::SourceCaller<'p>>,
        sandbox: &str,
        expected_rev: u64,
        request_id: &str,
        selection: SourceBindingSelection<'_>,
    ) -> Result<Option<SandboxSnapshot>> {
        self.replay_materialization(
            actor.into(),
            sandbox,
            expected_rev,
            request_id,
            SourceInvocation::Fresh,
            AttachmentSelection::Binding(selection),
        )
    }

    /// Reject missing, abandoned or mismatched attachment/replacement
    /// requests before selecting a driver for explicit recovery.
    pub fn sandbox_replay_recovered_attachment(
        &self,
        actor: &PrincipalId,
        sandbox: &str,
        request_id: &str,
        request: SandboxMaterializationRequest<'_>,
    ) -> Result<Option<SandboxSnapshot>> {
        self.replay_materialization(
            actor.into(),
            sandbox,
            request.expected_rev,
            request_id,
            SourceInvocation::Recover,
            AttachmentSelection::Approved {
                anchor: request.anchor,
                replace: request.replace,
            },
        )
    }

    fn replay_materialization(
        &self,
        caller: crate::SourceCaller<'_>,
        sandbox: &str,
        expected_rev: u64,
        request_id: &str,
        invocation: SourceInvocation,
        selection: AttachmentSelection<'_>,
    ) -> Result<Option<SandboxSnapshot>> {
        let actor = caller.actor();
        owner(self)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let (_, receipt) = prior(&tx, actor, sandbox, request_id)?;
        if let Some(receipt) = &receipt {
            let ConstructionCandidate::SandboxAttachment { boundary, .. } = &receipt.candidate
            else {
                return Err(Error::Storage("attachment boundary unavailable"));
            };
            let matches = match selection {
                AttachmentSelection::Approved { anchor, replace } => {
                    boundary.replace == replace && boundary.anchor() == anchor
                }
                AttachmentSelection::Binding(binding) => boundary.anchor().selection() == binding,
            };
            if expected_rev != boundary.expected_rev || !matches {
                return Err(Error::Conflict("attachment request differs from original"));
            }
            SandboxMaterializationRequest {
                expected_rev,
                anchor: boundary.anchor(),
                replace: boundary.replace,
            }
            .require_original(sandbox, receipt)?;
            if matches!(invocation, SourceInvocation::Recover) && receipt.state.unresolved() {
                boundary.preflight_recovery_in(self, &tx, actor, sandbox)?;
            }
        } else if let AttachmentSelection::Binding(binding) = selection {
            // A new keyed setter supplies the name and CAS, but neither
            // the private version nor authority to replace the old one.
            let layout = observe_managed_in(self, &tx, actor, sandbox, Some(expected_rev))?;
            caller.check_writer(&layout.snapshot.project_ref, layout.writer_epoch)?;
            let replace = layout
                .bindings
                .iter()
                .any(|b| &b.binding.name == binding.name);
            layout.preflight_attachment(self, &tx, replace)?;
        }
        let result = if let Some(receipt) = invocation.applied(receipt.as_ref())? {
            if receipt.result_ref.as_deref() != Some(sandbox) {
                return Err(Error::Storage("published attachment Sandbox changed"));
            }
            Some(sandbox_owner::snapshot_with_sources(&tx, sandbox)?)
        } else {
            None
        };
        db(tx.commit())?;
        Ok(result)
    }

    /// Attach one absent name to an unused isolated layout or a managed
    /// layout (including held source-only empty) with one quiescent held
    /// Agent. Read-only plan under
    /// independent authority; persist Prepared and the complete source claim
    /// (plus exact layout reservation for an empty Sandbox) together.
    pub fn sandbox_prepare_attachment<'p>(
        &self,
        actor: impl Into<crate::SourceCaller<'p>>,
        sandbox: &str,
        expected_rev: u64,
        request_id: &str,
        anchor: SourceAnchor,
        plan: impl FnOnce(&SandboxAttachment, &str) -> Result<PreparedSourceOperation>,
    ) -> Result<PreparedSandboxAttachment<'_>> {
        self.prepare_materialization(
            actor.into(),
            sandbox,
            expected_rev,
            request_id,
            (anchor, false),
            plan,
        )
    }

    /// Replace the occupied name using the same original materialization
    /// receipt, in an unused layout or one exact held, quiescent Agent.
    /// The trusted host must reconcile disposal of the old exact descriptor
    /// and hold its proof together with the incoming proof.
    pub fn sandbox_prepare_replacement<'p>(
        &self,
        actor: impl Into<crate::SourceCaller<'p>>,
        sandbox: &str,
        expected_rev: u64,
        request_id: &str,
        anchor: SourceAnchor,
        plan: impl FnOnce(&SandboxAttachment, &str) -> Result<PreparedSourceOperation>,
    ) -> Result<PreparedSandboxAttachment<'_>> {
        self.prepare_materialization(
            actor.into(),
            sandbox,
            expected_rev,
            request_id,
            (anchor, true),
            plan,
        )
    }

    fn prepare_materialization(
        &self,
        caller: crate::SourceCaller<'_>,
        sandbox: &str,
        expected_rev: u64,
        request_id: &str,
        selection: (SourceAnchor, bool),
        plan: impl FnOnce(&SandboxAttachment, &str) -> Result<PreparedSourceOperation>,
    ) -> Result<PreparedSandboxAttachment<'_>> {
        let actor = caller.actor();
        let (anchor, replace) = selection;
        owner(self)?;
        anchor.validate()?;
        let (creator, observation, scope) = {
            let mut connection = self.connection()?;
            let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
            let creator = new_request(&tx, actor, sandbox, request_id)?;
            let layout = observe_managed_in(self, &tx, actor, sandbox, Some(expected_rev))?;
            caller.check_writer(&layout.snapshot.project_ref, layout.writer_epoch)?;
            self.source_set_limit()
                .admit(layout.bindings.len() + usize::from(!replace))?;
            if layout
                .bindings
                .iter()
                .any(|binding| binding.binding.name == anchor.name)
                != replace
            {
                return Err(Error::Conflict("source materialization requires the selected name to match its attach/replace mode"));
            }
            self.inner
                .source_drivers
                .reader()?
                .resolve(&anchor.pin()?)?;
            layout.require_unleased_first_layout_in(&tx)?;
            attachment_source_set(&layout.bindings, &anchor)?.require_unleased_in(&tx)?;
            let scope = StoreScope::load(&tx)?;
            db(tx.commit())?;
            (
                creator,
                SandboxAttachment {
                    layout,
                    baseline: SourceSet {
                        coverage: SourceCoverage::Selected,
                        anchors: vec![anchor],
                    },
                },
                scope,
            )
        };
        let prepare_id = id("sbxattach")?;
        let prepared = plan(&observation, &prepare_id)?;
        let boundary = AttachmentBoundary {
            project_ref: observation.snapshot().project_ref.clone(),
            expected_rev,
            writer_epoch: observation.layout.writer_epoch,
            layout_digest: observation.snapshot().layout_digest.clone(),
            bindings: observation.bindings().to_vec(),
            baseline: observation.baseline.clone(),
            replace,
            layout_reservation: first_layout_paths(observation.snapshot(), observation.bindings())?
                .map(|(root, cwd)| LayoutReservation::from_paths(root, cwd)),
        };
        let set = boundary.mutation_set(observation.snapshot())?;
        let receipt = ConstructionPreparation {
            operation: ConstructionOperation::SandboxSourceAttach,
            scope: creator.clone(),
            creator,
            parent_session_id: String::new(),
            parent_branch_id: String::new(),
            request_id: request_id.to_owned(),
            fingerprint: fingerprint(sandbox, expected_rev, boundary.anchor(), replace)?,
            state: PreparationState::Prepared,
            candidate: ConstructionCandidate::SandboxAttachment {
                sandbox: sandbox.to_owned(),
                prepare_id: prepare_id.clone(),
                boundary: Box::new(boundary),
            },
            task: None,
            sources: Some(PreparedSourceSet {
                prepare_id,
                operation: SourceOperationKind::Restore,
                sources: vec![NamedPreparedSource {
                    name: observation.anchor().name.clone(),
                    prepared,
                }],
            }),
            capture_boundary: None,
            restore_boundary: None,
            sandbox_boundary: None,
            result_ref: None,
            note: None,
        };
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if StoreScope::load(&tx)? != scope
            || new_request(&tx, actor, sandbox, request_id)? != receipt.creator
            || observe_managed_in(self, &tx, actor, sandbox, Some(expected_rev))?
                != observation.layout
        {
            return Err(Error::Conflict("attachment changed during planning"));
        }
        receipt.candidate.require_absent_in(&tx)?;
        observation.layout.require_unleased_first_layout_in(&tx)?;
        let barrier = construction_receipt::claim_sources_in(self, &tx, actor, &receipt, &set)?;
        db(tx.commit())?;
        Ok(PreparedSandboxAttachment {
            store: self,
            actor: actor.clone(),
            receipt,
            barrier,
            observation,
        })
    }

    /// A Rejected attachment is terminal even if the unchanged old
    /// layout has subsequently acquired other bindings. Verify the exact
    /// original indexed claim, never re-observe a later layout as custody.
    pub fn sandbox_replay_abandoned_attachment(
        &self,
        actor: &PrincipalId,
        sandbox: &str,
        request_id: &str,
        request: SandboxMaterializationRequest<'_>,
    ) -> Result<bool> {
        owner(self)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let (_, receipt) = prior(&tx, actor, sandbox, request_id)?;
        let receipt = receipt.ok_or(Error::Denied("original attachment unavailable"))?;
        request.require_original(sandbox, &receipt)?;
        require_abandonable(Some(receipt.state))?;
        let rejected = rejected_attachment_in(&tx, &receipt)?;
        db(tx.commit())?;
        Ok(rejected)
    }

    fn resume_attachment(
        &self,
        actor: &PrincipalId,
        sandbox: &str,
        request_id: &str,
        intent: SourceRecovery<()>,
        exact: Option<SandboxMaterializationRequest<'_>>,
    ) -> Result<Option<PreparedSandboxAttachment<'_>>> {
        owner(self)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (_, receipt) = prior(&tx, actor, sandbox, request_id)?;
        let receipt = receipt.ok_or(Error::Denied("original attachment unavailable"))?;
        if let Some(request) = exact {
            request.require_original(sandbox, &receipt)?;
        }
        if matches!(intent, SourceRecovery::Abandon) && rejected_attachment_in(&tx, &receipt)? {
            return Ok(None);
        }
        if !receipt.state.unresolved() {
            return Err(Error::Conflict("attachment already terminal"));
        }
        let ConstructionCandidate::SandboxAttachment { boundary, .. } = &receipt.candidate else {
            return Err(Error::Storage("attachment boundary unavailable"));
        };
        receipt.candidate.require_absent_in(&tx)?;
        let layout = observe_managed_in(self, &tx, actor, sandbox, Some(boundary.expected_rev))?;
        if matches!(intent, SourceRecovery::Publish(())) {
            boundary.require_publishable(self, layout.writer_epoch)?;
        }
        let registry = self.inner.source_drivers.reader()?;
        boundary.require_compatible(&registry)?;
        receipt.require_compatible(&registry, None)?;
        let barrier = self.recover_source_mutation_barrier_in(
            &tx,
            &boundary.mutation_set(&layout.snapshot)?,
            receipt.candidate.prepare_id(),
        )?;
        construction_receipt::require_unpublished_sources_in(&tx, actor, &receipt, &barrier)?;
        let observation = SandboxAttachment {
            layout,
            baseline: boundary.baseline.clone(),
        };
        db(tx.commit())?;
        Ok(Some(PreparedSandboxAttachment {
            store: self,
            actor: actor.clone(),
            receipt,
            barrier,
            observation,
        }))
    }

    /// Reclaim only a publishable attachment or replacement. Keep
    /// inspection and authorized cleanup available across writer changes.
    pub fn sandbox_resume_attachment(
        &self,
        actor: &PrincipalId,
        sandbox: &str,
        request_id: &str,
        exact: Option<SandboxMaterializationRequest<'_>>,
    ) -> Result<PreparedSandboxAttachment<'_>> {
        self.resume_attachment(
            actor,
            sandbox,
            request_id,
            SourceRecovery::Publish(()),
            exact,
        )?
        .ok_or(Error::Conflict(
            "materialization has no unresolved candidate",
        ))
    }

    /// Reclaim the original Prepared owner for explicit driver recovery.
    /// This is not permission to repeat an uncertain materialization.
    /// A continuation must prove exact absence of surviving effects first.
    pub fn sandbox_recover_attachment(
        &self,
        actor: &PrincipalId,
        sandbox: &str,
        request_id: &str,
    ) -> Result<PreparedSandboxAttachment<'_>> {
        self.resume_attachment(actor, sandbox, request_id, SourceRecovery::Inspect, None)?
            .ok_or(Error::Conflict(
                "materialization has no unresolved candidate",
            ))
    }

    pub fn sandbox_inspect_attachment(
        &self,
        actor: &PrincipalId,
        sandbox: &str,
        request_id: &str,
        inspect: impl FnOnce(
            &SourceDriverRegistryReader,
            &SandboxAttachment,
            &PreparedSourceOperation,
        ) -> Result<RecoveryInspection<SourceBinding>>,
    ) -> Result<InspectedSandboxAttachment<'_>> {
        self.sandbox_recover_attachment(actor, sandbox, request_id)?
            .inspect(inspect)
    }

    /// Reclaim the original exact request for inspection or explicit
    /// driver-proven continuation, never a new preparation.
    pub fn sandbox_recover_attachment_exact(
        &self,
        actor: &PrincipalId,
        sandbox: &str,
        request_id: &str,
        request: SandboxMaterializationRequest<'_>,
    ) -> Result<PreparedSandboxAttachment<'_>> {
        self.resume_attachment(
            actor,
            sandbox,
            request_id,
            SourceRecovery::Inspect,
            Some(request),
        )?
        .ok_or(Error::Conflict(
            "materialization has no unresolved candidate",
        ))
    }

    /// Recover only the original semantic attachment request, before
    /// reclaiming its source claim or invoking physical inspection.
    pub fn sandbox_inspect_attachment_exact(
        &self,
        actor: &PrincipalId,
        sandbox: &str,
        request_id: &str,
        request: SandboxMaterializationRequest<'_>,
        inspect: impl FnOnce(
            &SourceDriverRegistryReader,
            &SandboxAttachment,
            &PreparedSourceOperation,
        ) -> Result<RecoveryInspection<SourceBinding>>,
    ) -> Result<InspectedSandboxAttachment<'_>> {
        self.sandbox_recover_attachment_exact(actor, sandbox, request_id, request)?
            .inspect(inspect)
    }

    /// Reconcile only the exact unpublished request and its original
    /// prepared descriptor; no recovery of an Applied attachment.
    pub fn sandbox_abandon_attachment_exact<F>(
        &self,
        actor: &PrincipalId,
        sandbox: &str,
        request_id: &str,
        request: SandboxMaterializationRequest<'_>,
        reconcile: impl FnOnce(
            &SourceDriverRegistryReader,
            &SandboxAttachment,
            &PreparedSourceOperation,
        ) -> Result<F>,
    ) -> Result<()> {
        match self.resume_attachment(
            actor,
            sandbox,
            request_id,
            SourceRecovery::Abandon,
            Some(request),
        )? {
            Some(prepared) => prepared.abandon(reconcile),
            None => Ok(()),
        }
    }

    pub fn sandbox_abandon_attachment<F>(
        &self,
        actor: &PrincipalId,
        sandbox: &str,
        request_id: &str,
        reconcile: impl FnOnce(
            &SourceDriverRegistryReader,
            &SandboxAttachment,
            &PreparedSourceOperation,
        ) -> Result<F>,
    ) -> Result<()> {
        match self.resume_attachment(actor, sandbox, request_id, SourceRecovery::Abandon, None)? {
            Some(prepared) => prepared.abandon(reconcile),
            None => Ok(()),
        }
    }
}
