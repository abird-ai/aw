//! Inspect the original prepared operation, including after owner restart.
//! Recovery only reclaims existing hazards; it does not execute, plan, or
//! publish external effects.

use super::*;
use crate::checkpoint_owner::{
    publish_in, snapshot_in, validate_retained_anchors, CheckpointSnapshot, Publication,
};
use aw_agent_core::{
    ExternalEvidence, RecoveryInspection, SourceAnchor, SourcePublicationFence,
    SourcePublicationProof, SourceSet,
};

/// Exact inspected anchors and evidence, under the original operation's
/// complete live Store-local barrier. Evidence identities are not provider
/// fences. Publication must independently revalidate authority, the exact
/// driver results and any required live provider fence through commit.
#[must_use = "retain the inspected capture until publication or recovery"]
pub struct InspectedCheckpointCapture<'a> {
    capture: PreparedCheckpointCapture<'a>,
    sources: SourceSet,
    evidence: Vec<ExternalEvidence>,
}

impl InspectedCheckpointCapture<'_> {
    pub fn checkpoint_id(&self) -> &str {
        self.capture.checkpoint_id()
    }

    pub fn source_set(&self) -> &SourceSet {
        &self.sources
    }

    /// Canonical source order, matching source_set().anchors.
    pub fn evidence(&self) -> &[ExternalEvidence] {
        &self.evidence
    }

    /// Store-side boundary check only, not publication authorization.
    pub fn revalidate(&self) -> Result<()> {
        self.capture.revalidate()
    }

    pub fn mark_unknown(self) -> Result<()> {
        self.capture.mark_unknown()
    }

    /// Trusted publication of the exact inspected operation. The verifier
    /// must revalidate every original driver descriptor, captured fingerprint,
    /// retained anchor and current source/capture authority. It must return
    /// immutable/non-revocable proof or own the actual provider-enforced
    /// guard for each source in canonical order, not a saved fence handle.
    /// Guards remain owned through the complete SQLite publication commit.
    ///
    /// This is a lower host seam, not model/RPC admission. The caller must
    /// hold source authority independently of Agent view and the local barrier.
    pub fn publish<F: SourcePublicationFence>(
        self,
        verify: impl FnOnce(
            &SourceDriverRegistryReader,
            &[VersionedSourceBinding],
            &PreparedSourceSet,
            &SourceSet,
            &[ExternalEvidence],
        ) -> Result<Vec<SourcePublicationProof<F>>>,
    ) -> Result<CheckpointSnapshot> {
        let result = (|| {
            let capture = &self.capture;
            let boundary = capture.boundary();
            let registry = capture.current_registry()?;
            let proofs = verify(
                &registry,
                &boundary.bindings,
                capture.sources(),
                &self.sources,
                &self.evidence,
            )?;
            capture.require_current()?;
            let validation = capture.validate_current_sources(&registry).and_then(|()| {
                validate_retained_anchors(&registry, capture.checkpoint_id(), &self.sources.anchors)
            });
            construction_receipt::publish_sources(
                capture.store,
                &capture.actor,
                &capture.receipt,
                &capture.barrier,
                &self.evidence,
                proofs,
                |tx| {
                    capture.require_current_boundary_in(tx)?;
                    validation?;
                    publish_in(
                        tx,
                        capture.store.inner.source_limit,
                        Publication {
                            actor: &capture.actor,
                            checkpoint: capture.checkpoint_id(),
                            source: capture.receipt.origin(),
                            history_base_id: &boundary.history_base_id,
                            sources: &self.sources,
                            note: boundary.checkpoint_note.as_deref(),
                            creator: &capture.receipt.creator,
                            request_id: &capture.receipt.request_id,
                            request_fingerprint: &capture.receipt.fingerprint,
                        },
                    )?;
                    let snapshot = snapshot_in(tx, &capture.actor, capture.checkpoint_id())?;
                    Ok((snapshot.id.clone(), snapshot))
                },
            )
        })();
        match result {
            Ok(snapshot) => Ok(snapshot),
            Err(error) => {
                self.capture.mark_unknown()?;
                Err(error)
            }
        }
    }
}

fn require_inspection_authority_in(
    tx: &Connection,
    actor: &PrincipalId,
    receipt: &ConstructionPreparation,
) -> Result<()> {
    receipt.require_actor(tx, actor)?;
    let boundary = receipt.capture_boundary.as_ref().ok_or(Error::Conflict(
        "capture receipt has no exact recovery boundary",
    ))?;
    let sources = receipt
        .sources
        .as_ref()
        .ok_or(Error::Storage("capture descriptors missing"))?;
    if receipt.operation != ConstructionOperation::CheckpointCreate || !receipt.state.unresolved() {
        return Err(Error::Conflict("checkpoint capture is not unresolved"));
    }
    agent_owner::authorize_permission(tx, actor, receipt.origin(), AgentPermission::View)?;
    if agent_owner::canonical_ref(tx, receipt.origin())? != boundary.agent_ref {
        return Err(Error::Conflict("capture origin identity changed"));
    }
    boundary.validate(sources)
}

impl<'a> PreparedCheckpointCapture<'a> {
    fn require_inspectable(&self) -> Result<()> {
        let mut connection = self.store.connection()?;
        let tx = db(connection.transaction())?;
        self.require_receipt_in(&tx)?;
        require_inspection_authority_in(&tx, &self.actor, &self.receipt)?;
        db(tx.commit())
    }

    fn inspection_registry(&self) -> Result<SourceDriverRegistryReader> {
        self.require_inspectable()?;
        let registry = self.store.inner.source_drivers.reader()?;
        let validation = self.receipt.require_compatible(&registry, None);
        self.require_inspectable()?;
        validation?;
        Ok(registry)
    }

    /// Abandon this original unpublished capture under its live custody.
    /// The trusted reconciler proves release/absence of every original
    /// retention effect, excluding live dependencies and keeping external
    /// authority/fences through final settlement.
    pub fn abandon<F>(
        self,
        reconcile: impl FnOnce(
            &SourceDriverRegistryReader,
            &[VersionedSourceBinding],
            &PreparedSourceSet,
        ) -> Result<F>,
    ) -> Result<()> {
        construction_receipt::reconcile_unpublished_sources(
            self.store,
            &self.actor,
            &self.receipt,
            &self.barrier,
            || {
                let registry = self.inspection_registry()?;
                reconcile(&registry, self.bindings(), self.sources())
            },
        )
    }

    /// Read-only driver inspection, on the exact original descriptors. The
    /// trusted host must independently authorize the complete source set and
    /// dispatch each operation using the compatible registered driver. No
    /// missing/partial result authorizes another execution, even NotStarted.
    /// A changed Store boundary may be inspected but cannot be published.
    pub fn inspect(
        self,
        inspect: impl FnOnce(
            &SourceDriverRegistryReader,
            &[VersionedSourceBinding],
            &PreparedSourceSet,
        ) -> Result<Vec<RecoveryInspection<SourceAnchor>>>,
    ) -> Result<InspectedCheckpointCapture<'a>> {
        let result = (|| {
            let registry = self.inspection_registry()?;
            let boundary = self.boundary();
            let inspections = inspect(&registry, &boundary.bindings, self.sources());
            self.require_inspectable()?;
            let inspections = inspections?;
            if inspections.len() != boundary.bindings.len() {
                return Err(Error::Conflict(
                    "inspection must account for the complete source set",
                ));
            }
            let mut anchors = Vec::with_capacity(inspections.len());
            let mut evidence = Vec::with_capacity(inspections.len());
            for (version, inspection) in boundary.bindings.iter().zip(inspections) {
                let RecoveryInspection::Completed {
                    result: anchor,
                    evidence: proof,
                } = inspection
                else {
                    return Err(Error::Conflict(
                        "checkpoint capture is incomplete; inspect or reconcile before any retry",
                    ));
                };
                anchor.validate()?;
                proof.validate()?;
                let binding = &version.binding;
                if anchor.selection() != binding.selection() {
                    return Err(Error::Conflict(
                        "inspected anchor differs from the selected binding",
                    ));
                }
                anchors.push(anchor);
                evidence.push(proof);
            }
            let sources = SourceSet {
                coverage: boundary.selection.coverage(),
                anchors,
            };
            sources.validate()?;
            let validation = self
                .receipt
                .require_compatible(&registry, None)
                .and_then(|()| {
                    validate_retained_anchors(&registry, self.checkpoint_id(), &sources.anchors)
                });
            self.require_inspectable()?;
            validation?;
            Ok((sources, evidence))
        })();
        match result {
            Ok((sources, evidence)) => Ok(InspectedCheckpointCapture {
                capture: self,
                sources,
                evidence,
            }),
            Err(error) => {
                self.mark_unknown()?;
                Err(error)
            }
        }
    }
}

// Recovery names the original canonical Agent even when creation used
// `.`. Never resolve an alias or infer an Agent from shared bindings.
fn recovery_receipt_in(
    connection: &Connection,
    actor: &PrincipalId,
    request_id: &str,
    request: Option<&CheckpointCaptureRequest<'_>>,
) -> Result<ConstructionPreparation> {
    let creator = user_for_principal(connection, actor)?
        .ok_or(Error::Denied("checkpoint caller is inactive or unknown"))?;
    let receipt = construction_receipt::lookup_in(
        connection,
        ConstructionOperation::CheckpointCreate,
        &creator,
        request_id,
    )?
    .ok_or(Error::Denied("checkpoint recovery receipt unavailable"))?;
    if let Some(request) = request {
        if !request.matches_recovery(&receipt)? {
            return Err(Error::Denied(
                "checkpoint recovery request differs from original semantics",
            ));
        }
    }
    Ok(receipt)
}

fn require_recoverable_in(
    connection: &Connection,
    actor: &PrincipalId,
    receipt: &ConstructionPreparation,
) -> Result<u64> {
    require_inspection_authority_in(connection, actor, receipt)?;
    let published: bool = db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM checkpoints WHERE checkpoint_id=?1
            OR (created_by=?2 AND request_id=?3))",
        params![
            receipt.candidate.prepare_id(),
            receipt.creator,
            receipt.request_id
        ],
        |row| row.get(0),
    ))?;
    if published {
        return Err(Error::Conflict(
            "checkpoint recovery already has a published resource",
        ));
    }
    Ok(
        crate::workspace_writer::require_workspace_writer_for_session(
            connection,
            receipt.origin().session,
        )?
        .writer_epoch,
    )
}

impl SessionStore {
    /// Explicit operator preflight, not RPC replay. Only the original
    /// canonical Agent may inspect an alias-based capture. No driver access.
    pub fn checkpoint_replay_recovered_capture(
        &self,
        actor: &PrincipalId,
        request: &CheckpointCaptureRequest<'_>,
        request_id: &str,
    ) -> Result<Option<CheckpointSnapshot>> {
        label(request_id, 256)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let receipt = recovery_receipt_in(&tx, actor, request_id, Some(request))?;
        if receipt.state.unresolved() {
            return Ok(None);
        }
        let result = super::super::replay_in(
            &tx,
            actor,
            &receipt.creator,
            request_id,
            &receipt.fingerprint,
        )?
        .ok_or(Error::Storage("missing published checkpoint"))?;
        if receipt.state != PreparationState::Applied
            || result.id != receipt.candidate.prepare_id()
            || result.source_agent_ref != request.reference
        {
            return Err(Error::Conflict("checkpoint recovery result changed"));
        }
        db(tx.commit())?;
        Ok(Some(result))
    }

    /// Trusted recovery of an unresolved receipt, by its original caller
    /// and request identity. No contextual target resolution, planning,
    /// creation or automatic execution occurs. An active live barrier is
    /// never stolen. Only the complete exact original hazard set may be
    /// reclaimed. A stale capture boundary remains inspectable under current
    /// disclosure and source authority, but revalidation will deny publication.
    pub fn checkpoint_inspect_capture(
        &self,
        actor: &PrincipalId,
        request_id: &str,
        inspect: impl FnOnce(
            &SourceDriverRegistryReader,
            &[VersionedSourceBinding],
            &PreparedSourceSet,
        ) -> Result<Vec<RecoveryInspection<SourceAnchor>>>,
    ) -> Result<InspectedCheckpointCapture<'_>> {
        self.recover_checkpoint_capture(actor, request_id, None)?
            .ok_or(Error::Conflict(
                "checkpoint capture candidate already reconciled",
            ))?
            .inspect(inspect)
    }

    /// Recover only the exact original semantic request. A host configuring a
    /// current Agent must not inspect another Agent's unresolved capture even
    /// if both share a Sandbox and the same named physical sources.
    pub fn checkpoint_inspect_capture_exact(
        &self,
        actor: &PrincipalId,
        request: &CheckpointCaptureRequest<'_>,
        request_id: &str,
        inspect: impl FnOnce(
            &SourceDriverRegistryReader,
            &[VersionedSourceBinding],
            &PreparedSourceSet,
        ) -> Result<Vec<RecoveryInspection<SourceAnchor>>>,
    ) -> Result<InspectedCheckpointCapture<'_>> {
        self.recover_checkpoint_capture(actor, request_id, Some(request))?
            .ok_or(Error::Conflict(
                "checkpoint capture candidate already reconciled",
            ))?
            .inspect(inspect)
    }

    /// Reconcile the original abandoned capture after a crash. Never
    /// steal active custody or create a new candidate on replay.
    pub fn checkpoint_abandon_capture<F>(
        &self,
        actor: &PrincipalId,
        request_id: &str,
        reconcile: impl FnOnce(
            &SourceDriverRegistryReader,
            &[VersionedSourceBinding],
            &PreparedSourceSet,
        ) -> Result<F>,
    ) -> Result<()> {
        match self.recover_checkpoint_capture(actor, request_id, None)? {
            Some(capture) => capture.abandon(reconcile),
            None => Ok(()),
        }
    }

    /// Explicit abandonment of the original semantic capture request. The
    /// terminal Rejected fact needs no fresh source authorization or driver.
    pub fn checkpoint_abandon_capture_exact<F>(
        &self,
        actor: &PrincipalId,
        request: &CheckpointCaptureRequest<'_>,
        request_id: &str,
        reconcile: impl FnOnce(
            &SourceDriverRegistryReader,
            &[VersionedSourceBinding],
            &PreparedSourceSet,
        ) -> Result<F>,
    ) -> Result<()> {
        match self.recover_checkpoint_capture(actor, request_id, Some(request))? {
            Some(capture) => capture.abandon(reconcile),
            None => Ok(()),
        }
    }

    fn recover_checkpoint_capture(
        &self,
        actor: &PrincipalId,
        request_id: &str,
        request: Option<&CheckpointCaptureRequest<'_>>,
    ) -> Result<Option<PreparedCheckpointCapture<'_>>> {
        label(request_id, 256)?;
        if self.inner.mode != crate::StoreMode::OwnerLock {
            return Err(Error::Denied(
                "checkpoint recovery requires the exclusive Store owner",
            ));
        }
        let Some((receipt, writer_epoch, scope)) = self.read_agent_snapshot(|c| {
            let receipt = recovery_receipt_in(c, actor, request_id, request)?;
            if construction_receipt::is_reconciled_in(c, &receipt)? {
                return Ok(None);
            }
            let writer = require_recoverable_in(c, actor, &receipt)?;
            Ok(Some((receipt, writer, StoreScope::load(c)?)))
        })?
        else {
            return Ok(None);
        };
        let set = receipt
            .capture_boundary
            .as_ref()
            .ok_or(Error::Conflict(
                "capture receipt has no exact recovery boundary",
            ))?
            .mutation_set()?;
        let registry = self.inner.source_drivers.reader()?;
        let validation = receipt.require_compatible(&registry, None);
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if StoreScope::load(&tx)? != scope
            || recovery_receipt_in(&tx, actor, request_id, request)? != receipt
            || require_recoverable_in(&tx, actor, &receipt)? != writer_epoch
        {
            return Err(Error::Conflict(
                "checkpoint recovery changed during validation",
            ));
        }
        validation?;
        let barrier =
            self.recover_source_mutation_barrier_in(&tx, &set, receipt.candidate.prepare_id())?;
        db(tx.commit())?;
        Ok(Some(PreparedCheckpointCapture {
            store: self,
            actor: actor.clone(),
            receipt,
            writer_epoch,
            barrier,
        }))
    }
}
