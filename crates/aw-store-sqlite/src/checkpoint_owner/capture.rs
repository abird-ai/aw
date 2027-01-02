//! Source-bearing checkpoint preparation. The host authorizes source
//! capture and supplies read-only driver planning; no effect or publication
//! occurs here. A Prepared receipt and its complete local barrier commit
//! together.
use crate::{
    agent_owner::{self, AgentKey, AgentPermission},
    construction_receipt::{
        self, CheckedSourceClaim, ConstructionCandidate, ConstructionOperation,
        ConstructionPreparation, PreparationState,
    },
    db, history_owner, id, label,
    sandbox_owner::{
        self, open_binding_in,
        source_bindings::{self, VersionedSourceBinding},
    },
    store_scope::StoreScope,
    user_for_principal, Error, Result, SessionStore, SourceMutationBarrier, SourceMutationSet,
};
use aw_agent_core::{
    validate_source_set_hard_limit, CheckpointPolicy, PreparedSourceSet, PrincipalId,
    SourceCoverage, SourceDriverRegistryReader, SourceName, SourceOperationKind, SourceSetLimit,
};
use rusqlite::{params, Connection, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Automatic or explicitly named source selection. An empty Auto set
/// uses the common history-only publication path with Auto coverage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "mode", content = "names")]
pub enum CheckpointCaptureSelection {
    Auto,
    Named(Vec<SourceName>),
}

impl CheckpointCaptureSelection {
    fn canonicalize(mut self) -> Result<Self> {
        if let Self::Named(names) = &mut self {
            validate_source_set_hard_limit(names.len())?;
            for name in names.iter() {
                name.validate()?;
            }
            names.sort_unstable_by(|a, b| a.as_str().cmp(b.as_str()));
            if names.is_empty() || names.windows(2).any(|pair| pair[0] == pair[1]) {
                return Err(Error::Config(
                    "selected checkpoint sources must be nonempty and unique".into(),
                ));
            }
        }
        Ok(self)
    }

    fn names(&self) -> Option<&[SourceName]> {
        match self {
            Self::Auto => None,
            Self::Named(names) => Some(names),
        }
    }

    pub fn coverage(&self) -> SourceCoverage {
        match self {
            Self::Auto => SourceCoverage::AutoAllRequired,
            Self::Named(_) => SourceCoverage::Selected,
        }
    }
}

/// Literal selector on creation/replay; exact canonical Agent for offline
/// recovery. The host supplies the original request ID separately.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckpointCaptureRequest<'a> {
    pub reference: &'a str,
    pub selection: CheckpointCaptureSelection,
    pub note: Option<&'a str>,
}

impl CheckpointCaptureRequest<'_> {
    fn matches_recovery(&self, receipt: &ConstructionPreparation) -> Result<bool> {
        let boundary = receipt.capture_boundary.as_ref().ok_or(Error::Conflict(
            "capture receipt has no exact recovery boundary",
        ))?;
        if self.reference != boundary.agent_ref
            || self.note != boundary.checkpoint_note.as_deref()
            || self.selection.clone().canonicalize()? != boundary.selection
        {
            return Ok(false);
        }
        Ok(
            receipt.fingerprint == fingerprint(self.reference, &boundary.selection, self.note)?
                || receipt.fingerprint == fingerprint(".", &boundary.selection, self.note)?,
        )
    }
}

/// Durable, exact Store-owned capture inputs; not source authority.
/// Current compatibility is diagnostic, so it is not part of this identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CaptureBoundary {
    pub(crate) agent_ref: String,
    pub(crate) sandbox_ref: String,
    pub(crate) sandbox_rev: u64,
    pub(crate) history_base_id: String,
    pub(crate) access_generation: [u8; 32],
    pub(crate) selection: CheckpointCaptureSelection,
    pub(crate) bindings: Vec<VersionedSourceBinding>,
    pub(crate) checkpoint_note: Option<String>,
}

impl CaptureBoundary {
    pub(crate) fn validate(&self, sources: &PreparedSourceSet) -> Result<()> {
        label(&self.agent_ref, 2048)?;
        label(&self.sandbox_ref, 2048)?;
        label(&self.history_base_id, 128)?;
        if let Some(note) = &self.checkpoint_note {
            label(note, 2048)?;
        }
        validate_source_set_hard_limit(self.bindings.len())?;
        if self.sandbox_rev == 0
            || self.bindings.is_empty()
            || self.bindings.len() != sources.sources.len()
            || sources.operation != SourceOperationKind::Capture
        {
            return Err(Error::Conflict("invalid checkpoint capture boundary"));
        }
        // Both collections are bounded. The descriptor is driver-owned,
        // but the name and driver must match the exact selected binding.
        // Canonical name order means no lookup or extra indexing is needed.
        for (binding, source) in self.bindings.iter().zip(&sources.sources) {
            binding.validate()?;
            if binding.binding.name != source.name
                || binding.binding.driver != source.prepared.descriptor.driver
            {
                return Err(Error::Conflict(
                    "prepared descriptor does not match selected SourceBinding",
                ));
            }
            if self.selection == CheckpointCaptureSelection::Auto
                && binding.binding.checkpoint_policy != CheckpointPolicy::Required
            {
                return Err(Error::Conflict(
                    "automatic capture includes an ephemeral binding",
                ));
            }
        }
        if self
            .bindings
            .windows(2)
            .any(|pair| pair[0].binding.name.as_str() >= pair[1].binding.name.as_str())
        {
            return Err(Error::Conflict(
                "capture bindings are not unique and canonical",
            ));
        }
        if let Some(names) = self.selection.names() {
            if names.len() != self.bindings.len()
                || !names
                    .iter()
                    .zip(&self.bindings)
                    .all(|(name, binding)| *name == binding.binding.name)
            {
                return Err(Error::Conflict(
                    "capture bindings do not match selected names",
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn mutation_set(&self) -> Result<SourceMutationSet> {
        SourceMutationSet::from_binding_refs(self.bindings.iter().map(|binding| &binding.binding))
    }
}

pub(super) fn require_empty_auto_in(connection: &Connection, origin: AgentKey<'_>) -> Result<()> {
    let (sandbox, _) = open_binding_in(connection, origin)?;
    let required: bool = db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sandbox_source_bindings_current
         WHERE sandbox_id=?1 AND checkpoint_policy='required')",
        [&sandbox],
        |row| row.get(0),
    ))?;
    if required {
        return Err(Error::Conflict(
            "automatic checkpoint requires captured sources",
        ));
    }
    Ok(())
}

fn observe_inputs_in(
    connection: &Connection,
    actor: &PrincipalId,
    origin: AgentKey<'_>,
    selection: &CheckpointCaptureSelection,
    note: Option<&str>,
    limit: SourceSetLimit,
) -> Result<CaptureBoundary> {
    let access =
        agent_owner::authorize_permission(connection, actor, origin, AgentPermission::View)?;
    let agent_ref = agent_owner::canonical_ref(connection, origin)?;
    let (sandbox_ref, sandbox_rev) = open_binding_in(connection, origin)?;
    let sandbox = sandbox_owner::snapshot_row(connection, &sandbox_ref)?;
    sandbox_owner::require_layout_quiescent_in(connection, &sandbox)?;
    sandbox.require_source_input_in(connection)?;
    let bindings =
        source_bindings::select_inputs_in(connection, &sandbox_ref, selection.names(), limit)?;
    if bindings.is_empty() {
        return Err(Error::Conflict(
            "automatic selection has no required sources; use empty Auto capture",
        ));
    }
    let history = history_owner::seal_in(connection, origin.session, origin.branch)?;
    Ok(CaptureBoundary {
        agent_ref,
        sandbox_ref,
        sandbox_rev,
        history_base_id: history.id,
        access_generation: access.access_generation,
        selection: selection.clone(),
        bindings,
        checkpoint_note: note.map(str::to_owned),
    })
}

fn require_new_request(connection: &Connection, creator: &str, request_id: &str) -> Result<()> {
    let existing: bool = db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM checkpoints WHERE created_by=?1 AND request_id=?2)",
        params![creator, request_id],
        |row| row.get(0),
    ))?;
    if existing
        || construction_receipt::lookup_in(
            connection,
            ConstructionOperation::CheckpointCreate,
            creator,
            request_id,
        )?
        .is_some()
    {
        return Err(Error::Conflict(
            "checkpoint request is non-retryable; inspect original result or receipt",
        ));
    }
    Ok(())
}

pub(super) fn fingerprint(
    reference: &str,
    selection: &CheckpointCaptureSelection,
    note: Option<&str>,
) -> Result<String> {
    let request = crate::json(&(reference, selection, note))?;
    let mut hash = Sha256::new();
    hash.update(b"aw-checkpoint-create-sources-v1\0");
    hash.update(request.as_bytes());
    Ok(format!("{:x}", hash.finalize()))
}

mod recovery;
pub use recovery::InspectedCheckpointCapture;

/// Trusted, live Prepared checkpoint capture. No Clone, no implicit release.
/// Driver effects still require independently held source authority. Only
/// inspected, revalidated results can enter the final publication boundary.
#[must_use = "retain the prepared capture until publication or recovery"]
pub struct PreparedCheckpointCapture<'a> {
    store: &'a SessionStore,
    actor: PrincipalId,
    receipt: ConstructionPreparation,
    // Live admission only. Offline inspection acquires its own local writer.
    writer_epoch: u64,
    barrier: SourceMutationBarrier,
}

impl PreparedCheckpointCapture<'_> {
    pub fn checkpoint_id(&self) -> &str {
        self.receipt.candidate.prepare_id()
    }

    pub fn sources(&self) -> &PreparedSourceSet {
        self.receipt
            .sources
            .as_ref()
            .expect("constructed with sources")
    }

    pub fn bindings(&self) -> &[VersionedSourceBinding] {
        &self.boundary().bindings
    }

    fn boundary(&self) -> &CaptureBoundary {
        self.receipt
            .capture_boundary
            .as_ref()
            .expect("constructed with capture boundary")
    }

    fn require_receipt_in(&self, tx: &Transaction<'_>) -> Result<()> {
        construction_receipt::require_current_sources_in(
            tx,
            &self.actor,
            &self.receipt,
            &self.barrier,
        )
    }

    /// Recheck the owner-specific boundary inside the publication transaction.
    /// The shared constructor separately checks the receipt and barrier.
    fn require_current_boundary_in(&self, tx: &Transaction<'_>) -> Result<()> {
        let boundary = self.boundary();
        crate::workspace_writer::verify_writer_epoch_for_session(
            tx,
            self.receipt.origin().session,
            self.writer_epoch,
        )?;
        let observed = observe_inputs_in(
            tx,
            &self.actor,
            self.receipt.origin(),
            &boundary.selection,
            boundary.checkpoint_note.as_deref(),
            self.store.inner.source_limit,
        )?;
        if &observed != boundary {
            return Err(Error::Conflict("checkpoint capture boundary changed"));
        }
        Ok(())
    }

    fn require_current(&self) -> Result<()> {
        let mut connection = self.store.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        self.require_receipt_in(&tx)?;
        self.require_current_boundary_in(&tx)?;
        db(tx.rollback())
    }

    fn validate_current_sources(&self, registry: &SourceDriverRegistryReader) -> Result<()> {
        source_bindings::validate_retained_bindings(registry, self.bindings(), None)?;
        self.receipt.require_compatible(registry, None)
    }

    fn current_registry(&self) -> Result<SourceDriverRegistryReader> {
        self.require_current()?;
        let registry = self.store.inner.source_drivers.reader()?;
        let validation = self.validate_current_sources(&registry);
        self.require_current()?;
        validation?;
        Ok(registry)
    }

    /// Revalidate before driver execution/inspection. This is not a
    /// publication token or a substitute for the final in-transaction check.
    pub fn revalidate(&self) -> Result<()> {
        self.current_registry().map(|_| ())
    }

    /// Record uncertain effect outcome and preserve the complete barrier as
    /// hazards in the same commit. Current view revocation does not allow
    /// forgetting the receipt or freeing an unresolved effect.
    pub fn mark_unknown(self) -> Result<()> {
        construction_receipt::mark_sources_unknown(
            self.store,
            &self.actor,
            &self.receipt,
            &self.barrier,
        )
    }
}

impl SessionStore {
    /// Replay the original source-bearing constructor request without planning
    /// or inspecting external effects. Current disclosure is checked on the
    /// published result; unresolved requests cannot become fresh invocations.
    pub fn checkpoint_replay_capture(
        &self,
        actor: &PrincipalId,
        reference: &str,
        selection: CheckpointCaptureSelection,
        note: Option<&str>,
        request_id: &str,
    ) -> Result<Option<super::CheckpointSnapshot>> {
        label(reference, 2048)?;
        label(request_id, 256)?;
        if let Some(note) = note {
            label(note, 2048)?;
        }
        let selection = selection.canonicalize()?;
        let fingerprint = fingerprint(reference, &selection, note)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let creator = user_for_principal(&tx, actor)?
            .ok_or(Error::Denied("checkpoint caller is inactive or unknown"))?;
        let result = super::replay_in(&tx, actor, &creator, request_id, &fingerprint)?;
        db(tx.commit())?;
        Ok(result)
    }

    /// Trusted lower host seam, not an RPC or a model grant. The caller must
    /// independently admit checkpoint-create and exact source capture
    /// authority. The planner is read-only and must authorize the *complete*
    /// observed set before inspecting driver content. It receives the
    /// owner-minted candidate ID and canonical named binding revisions.
    ///
    /// Planning occurs outside the SQLite transaction. No external effect
    /// may begin until this method returns the durably Prepared capture.
    /// Full source-bearing execution stays closed pending grant realization.
    pub fn checkpoint_prepare_capture(
        &self,
        actor: &PrincipalId,
        reference: &str,
        selection: CheckpointCaptureSelection,
        note: Option<&str>,
        request_id: &str,
        plan: impl FnOnce(&str, &[VersionedSourceBinding]) -> Result<PreparedSourceSet>,
    ) -> Result<PreparedCheckpointCapture<'_>> {
        self.checkpoint_prepare_capture_for(
            actor,
            None,
            CheckpointCaptureRequest {
                reference,
                selection,
                note,
            },
            request_id,
            |_, checkpoint, bindings| plan(checkpoint, bindings),
        )
    }

    /// As above, with optional trusted host context. Only a fresh claim
    /// resolves `.`. The planner receives the canonical Agent and candidate.
    pub fn checkpoint_prepare_capture_for<'p>(
        &self,
        caller: impl Into<crate::SourceCaller<'p>>,
        scope: Option<super::CheckpointCreateScope<'_>>,
        request: CheckpointCaptureRequest<'_>,
        request_id: &str,
        plan: impl FnOnce(&str, &str, &[VersionedSourceBinding]) -> Result<PreparedSourceSet>,
    ) -> Result<PreparedCheckpointCapture<'_>> {
        let caller = caller.into();
        let actor = caller.actor();
        let CheckpointCaptureRequest {
            reference,
            selection,
            note,
        } = request;
        label(reference, 2048)?;
        label(request_id, 256)?;
        if let Some(note) = note {
            label(note, 2048)?;
        }
        if self.inner.mode != crate::StoreMode::OwnerLock {
            return Err(Error::Denied(
                "checkpoint capture requires the exclusive persistent Store owner",
            ));
        }
        let limit = self.inner.source_limit;
        let selection = selection.canonicalize()?;
        let fingerprint = fingerprint(reference, &selection, note)?;
        let (creator, session, branch, boundary, writer_epoch, store_scope) = {
            let mut connection = self.connection()?;
            let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
            let creator = user_for_principal(&tx, actor)?
                .ok_or(Error::Denied("checkpoint caller is inactive or unknown"))?;
            require_new_request(&tx, &creator, request_id)?;
            let reference = match &scope {
                Some(scope) => scope.resolve(reference)?,
                None => reference,
            };
            let (session, branch) = agent_owner::key_for_ref(&tx, reference)?;
            let writer_epoch = super::checkpoint_writer(&tx, caller, &session, reference)?;
            let boundary = observe_inputs_in(
                &tx,
                actor,
                AgentKey::new(&session, &branch),
                &selection,
                note,
                limit,
            )?;
            let store_scope = StoreScope::load(&tx)?;
            // Do not leave a new HistoryBase on a refused observation.
            db(tx.rollback())?;
            (
                creator,
                session,
                branch,
                boundary,
                writer_epoch,
                store_scope,
            )
        };
        let mutation_set = boundary.mutation_set()?;
        let require_claimant_in = |c: &Connection, creator: &str, origin: AgentKey<'_>| {
            if StoreScope::load(c)? != store_scope
                || user_for_principal(c, actor)?.as_deref() != Some(creator)
            {
                return Err(Error::Conflict(
                    "Store or caller changed during checkpoint capture",
                ));
            }
            require_new_request(c, creator, request_id)?;
            crate::workspace_writer::verify_writer_epoch_for_session(
                c,
                origin.session,
                writer_epoch,
            )?;
            Ok(())
        };
        let require_current_in =
            |tx: &Connection, creator: &str, origin: AgentKey<'_>, expected: &CaptureBoundary| {
                require_claimant_in(tx, creator, origin)?;
                if observe_inputs_in(tx, actor, origin, &selection, note, limit)? != *expected {
                    return Err(Error::Conflict(
                        "checkpoint capture boundary changed during planning",
                    ));
                }
                Ok(())
            };
        {
            let registry = self.inner.source_drivers.reader()?;
            let validation =
                source_bindings::validate_retained_bindings(&registry, &boundary.bindings, None);
            let mut connection = self.connection()?;
            let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
            require_current_in(&tx, &creator, AgentKey::new(&session, &branch), &boundary)?;
            mutation_set.require_unleased_in(&tx)?;
            validation?;
            db(tx.commit())?;
        }
        let checkpoint = id("cp")?;
        let mut sources = plan(&boundary.agent_ref, &checkpoint, &boundary.bindings)?;
        sources.admit(limit)?;
        sources
            .sources
            .sort_unstable_by(|a, b| a.name.as_str().cmp(b.name.as_str()));
        boundary.validate(&sources)?;
        if sources.prepare_id != checkpoint {
            return Err(Error::Conflict(
                "source descriptors belong to another checkpoint candidate",
            ));
        }
        let receipt = ConstructionPreparation {
            operation: ConstructionOperation::CheckpointCreate,
            scope: creator.clone(),
            creator,
            parent_session_id: session,
            parent_branch_id: branch,
            request_id: request_id.to_owned(),
            fingerprint,
            state: PreparationState::Prepared,
            candidate: ConstructionCandidate::Checkpoint { checkpoint },
            task: None,
            sources: Some(sources),
            capture_boundary: Some(boundary),
            restore_boundary: None,
            sandbox_boundary: None,
            result_ref: None,
            note: None,
        };

        self.read_agent_snapshot(|c| {
            require_claimant_in(c, &receipt.creator, receipt.origin())?;
            agent_owner::authorize_permission(c, actor, receipt.origin(), AgentPermission::View)?;
            Ok(())
        })?;
        let compatibility = CheckedSourceClaim::for_capture(self, &receipt);
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        require_current_in(
            &tx,
            &receipt.creator,
            receipt.origin(),
            receipt
                .capture_boundary
                .as_ref()
                .expect("fresh capture boundary"),
        )?;
        let checked = compatibility?;
        let barrier = checked.claim_in(&tx, actor, &mutation_set)?;
        db(tx.commit())?;
        drop(checked);
        Ok(PreparedCheckpointCapture {
            store: self,
            actor: actor.clone(),
            receipt,
            writer_epoch,
            barrier,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_agent_core::{
        AccountOwner, BillingOwner, CredentialCustody, DriverKey, InvocationIdentity,
        NamedPreparedSource, Outcome, PreparedSourceOperation, RecoveryDescriptor, RecoveryField,
        RecoveryFieldKind, SchemaSupport, SourceDriverRegistry, SourceDriverSchemas, TurnJournal,
        TurnRecord as Turn, TurnStart,
    };
    use std::path::PathBuf;

    struct PrivateTemp(PathBuf);
    impl Drop for PrivateTemp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn plan_fixture(
        candidate: &str,
        bindings: &[VersionedSourceBinding],
    ) -> Result<PreparedSourceSet> {
        let sources = bindings
            .iter()
            .rev()
            .map(|version| {
                let binding = &version.binding;
                Ok(NamedPreparedSource {
                    name: binding.name.clone(),
                    prepared: PreparedSourceOperation::new(
                        SourceOperationKind::Capture,
                        RecoveryDescriptor::new(
                            binding.driver.clone(),
                            1,
                            candidate,
                            format!("{candidate}:{}", binding.name.as_str()),
                            vec![RecoveryField::new(
                                "source",
                                RecoveryFieldKind::Reference,
                                &binding.source_ref,
                            )?],
                        )?,
                    )?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(PreparedSourceSet {
            prepare_id: candidate.into(),
            operation: SourceOperationKind::Capture,
            sources,
        })
    }

    #[tokio::test]
    async fn capture_preparation_binds_exact_sources_history_and_receipt() {
        let temp = PrivateTemp(std::env::temp_dir().join(id("aw-capture-prepare").unwrap()));
        let actor = PrincipalId::new("internal:fixture:capture-owner").unwrap();
        let viewer = PrincipalId::new("internal:fixture:capture-viewer").unwrap();
        let driver = DriverKey::builtin("fixture-git").unwrap();
        let registry = SourceDriverRegistry::new();
        let schema = SchemaSupport::new(1, 1).unwrap();
        registry
            .register(
                driver.clone(),
                SourceDriverSchemas {
                    binding: schema,
                    anchor: schema,
                    recovery: schema,
                },
                crate::source_compatibility::Fixture(()),
            )
            .unwrap();
        let store =
            SessionStore::open_with_sources(&temp.0, registry, SourceSetLimit::new(3).unwrap())
                .unwrap();
        let layout = crate::SessionBinding {
            working_directory: PathBuf::from("/tmp"),
            tool_root: PathBuf::from("/tmp"),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        };
        let (session, branch) = store.create(&actor, "capture", layout.clone()).unwrap();
        let origin = AgentKey::new(&session.id, &branch.id);
        let reference = agent_owner::canonical_ref(&store.connection().unwrap(), origin).unwrap();
        let sandbox = store
            .agent_get(&actor, &reference)
            .unwrap()
            .sandbox_ref
            .unwrap();
        let domain = store.default_domain(&actor).unwrap();
        let viewer_ref = {
            let connection = store.connection().unwrap();
            let user = crate::ensure_user_for_principal(&connection, &viewer).unwrap();
            format!("/d:{}/i:{user}", domain.id)
        };
        let rev = store
            .agent_public_revision(&actor, &session.id, &branch.id)
            .unwrap();
        store
            .agent_access_set(
                &actor,
                &session.id,
                &branch.id,
                &viewer_ref,
                Some(crate::AgentPermissions {
                    view: true,
                    ..Default::default()
                }),
                rev,
            )
            .unwrap();
        assert!(store
            .checkpoint_prepare_capture(
                &viewer,
                &reference,
                CheckpointCaptureSelection::Auto,
                None,
                "host:empty",
                |_, _| panic!("empty automatic set must not inspect sources")
            )
            .is_err());

        let alias = store
            .sandbox_create_fresh(
                &actor,
                reference.rsplit_once("/a:").unwrap().0,
                &crate::SessionBinding {
                    working_directory: layout.working_directory.join("."),
                    tool_root: PathBuf::from("/tmp/capture-alias"),
                    ..layout
                },
            )
            .unwrap();

        // Real active Turn; source realization is still closed, so attach
        // fixture bindings only inside this test. No production rebind path.
        let (_, handle) = store.activate(&actor, &session.id, &branch.id).unwrap();
        let identity = InvocationIdentity {
            actor: actor.clone(),
            account_id: "fixture".into(),
            account_owner: AccountOwner::User(actor.clone()),
            payer: BillingOwner::User(actor.clone()),
            credential_custody: CredentialCustody::UserDevice("fixture".into()),
            credential_version: None,
            inference_executor: "local".into(),
            model: "fixture".into(),
            grant_revision: 1,
        };
        handle
            .begin(
                TurnStart {
                    turn_id: 1,
                    prompt: "settle".into(),
                    identity: identity.clone(),
                }
                .into(),
            )
            .await
            .unwrap();
        assert!(matches!(
            store.sandbox_close(&actor, &alias.canonical_ref, Some(alias.rev)),
            Err(Error::Conflict(
                "Sandbox layout has active work or unresolved execution hazards"
            ))
        ));
        {
            let connection = store.connection().unwrap();
            for (name, policy) in [
                ("code", "required"),
                ("data", "required"),
                ("cache", "ephemeral"),
            ] {
                connection.execute(
                    "INSERT INTO sandbox_source_bindings_current(
                         sandbox_id,source_name,driver_key,binding_schema,source_ref,materialization,
                         access,checkpoint_policy,binding_rev,compatibility
                     ) VALUES(?1,?2,?3,1,?4,?5,'rw',?6,1,'compatible')",
                    params![sandbox,name,crate::json(&driver).unwrap(),
                        format!("fixture-source:{name}"),format!("fixture-checkout:{name}"),policy],
                ).unwrap();
            }
        }
        assert!(store
            .checkpoint_prepare_capture(
                &viewer,
                &reference,
                CheckpointCaptureSelection::Auto,
                None,
                "host:busy",
                |_, _| panic!("active work must refuse before planning")
            )
            .is_err());
        handle
            .finish(
                Turn {
                    id: 1,
                    prompt: "settle".into(),
                    answer: "settled".into(),
                    model: identity.model,
                    profile: identity.account_id,
                    outcome: Outcome::Completed,
                    meta: None,
                    error: None,
                    actor: Some(actor.clone()),
                    tool_records: Vec::new(),
                    invocations: Vec::new(),
                    context_messages: Vec::new(),
                    needs_reconciliation: false,
                }
                .into(),
            )
            .await
            .unwrap();
        // A retained hazard still owns the original layout after the Run
        // finishes, even when the Sandbox names only a lexical alias.
        assert_eq!(
            store
                .connection()
                .unwrap()
                .execute(
                    "INSERT INTO hazards(run_id,session_id,root_key,state,updated_at)
                     SELECT id,session_id,root_key,'needs_inspection',?2 FROM runs
                     WHERE session_id=?1 AND turn_id=1",
                    params![session.id, crate::now()],
                )
                .unwrap(),
            1
        );
        assert!(matches!(
            store.sandbox_close(&actor, &alias.canonical_ref, Some(alias.rev)),
            Err(Error::Conflict(
                "Sandbox layout has active work or unresolved execution hazards"
            ))
        ));
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE hazards SET state='settled' WHERE session_id=?1",
                [&session.id],
            )
            .unwrap();
        assert!(matches!(
            store.checkpoint_prepare_capture(
                &viewer,
                &reference,
                CheckpointCaptureSelection::Auto,
                None,
                "host:alias",
                |_, _| panic!("open layout alias must block capture planning"),
            ),
            Err(Error::Conflict(
                "source input shares an open Sandbox layout"
            ))
        ));
        store
            .sandbox_close(&actor, &alias.canonical_ref, Some(alias.rev))
            .unwrap();
        let settled = store
            .checkpoint_create_history_only(&actor, &reference, None, "host:history")
            .unwrap();

        assert!(store
            .checkpoint_create_empty_auto(&actor, &reference, None, "host:not-empty-auto",)
            .is_err());

        // Named selection may include ephemeral sources, but not absent
        // names. Planning outside SQLite permits a concurrent logical edit;
        // stale observations cannot reserve effects.
        let named = CheckpointCaptureSelection::Named(vec![
            SourceName::new("code").unwrap(),
            SourceName::new("cache").unwrap(),
        ]);
        assert!(store
            .checkpoint_prepare_capture(
                &viewer,
                &reference,
                CheckpointCaptureSelection::Named(vec![SourceName::new("missing").unwrap()]),
                None,
                "host:missing",
                |_, _| panic!("missing source")
            )
            .is_err());
        assert!(store
            .checkpoint_prepare_capture(
                &viewer,
                &reference,
                named,
                None,
                "host:stale",
                |candidate, bindings| {
                    assert_eq!(
                        bindings
                            .iter()
                            .map(|b| b.binding.name.as_str())
                            .collect::<Vec<_>>(),
                        ["cache", "code"]
                    );
                    let plans = plan_fixture(candidate, bindings)?;
                    let connection = store.connection()?;
                    db(connection.execute(
                        "UPDATE sandbox_source_bindings_current SET binding_rev=binding_rev+1
                     WHERE sandbox_id=?1 AND source_name='code'",
                        [&sandbox],
                    ))?;
                    Ok(plans)
                }
            )
            .is_err());
        assert!(store
            .checkpoint_prepare_capture(
                &viewer,
                &reference,
                CheckpointCaptureSelection::Auto,
                None,
                "host:partial",
                |candidate, bindings| {
                    let mut plans = plan_fixture(candidate, bindings)?;
                    plans.sources.pop();
                    Ok(plans)
                }
            )
            .is_err());

        let prepared = store
            .checkpoint_prepare_capture(
                &viewer,
                &reference,
                CheckpointCaptureSelection::Auto,
                Some("capture"),
                "host:capture",
                |candidate, bindings| {
                    assert_eq!(
                        bindings
                            .iter()
                            .map(|b| b.binding.name.as_str())
                            .collect::<Vec<_>>(),
                        ["code", "data"]
                    );
                    plan_fixture(candidate, bindings)
                },
            )
            .unwrap();
        let candidate = prepared.checkpoint_id().to_owned();
        assert_eq!(prepared.boundary().history_base_id, settled.history_base_id);
        assert_eq!(prepared.bindings()[0].binding_rev, 2);
        assert_eq!(prepared.sources().sources[0].name.as_str(), "code");
        prepared.revalidate().unwrap();
        let set = prepared.boundary().mutation_set().unwrap();
        assert!(store
            .acquire_source_mutation_barrier(&set, "other")
            .is_err());
        assert!(store
            .checkpoint_prepare_capture(
                &viewer,
                &reference,
                CheckpointCaptureSelection::Auto,
                None,
                "host:blocked",
                |_, _| panic!("held source barrier must refuse before planning")
            )
            .is_err());
        assert!(store
            .checkpoint_prepare_capture(
                &viewer,
                "/not-a-target",
                CheckpointCaptureSelection::Auto,
                Some("capture"),
                "host:capture",
                |_, _| panic!("replay must not plan")
            )
            .is_err());
        assert!(store
            .checkpoint_create_history_only(&viewer, &reference, None, "host:capture")
            .is_err());
        {
            let connection = store.connection().unwrap();
            let receipt = construction_receipt::lookup_in(
                &connection,
                ConstructionOperation::CheckpointCreate,
                &prepared.receipt.creator,
                "host:capture",
            )
            .unwrap()
            .unwrap();
            assert_eq!(receipt, prepared.receipt);
            let count: i64 = connection
                .query_row(
                    "SELECT count(*) FROM local_coordination_leases WHERE scope_kind='execution'
                 AND run_id=?1 AND state='active'",
                    [&candidate],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 2);
            let count: i64 = connection
                .query_row("SELECT count(*) FROM checkpoints", [], |row| row.get(0))
                .unwrap();
            assert_eq!(count, 1);
        }

        // An exact history boundary and current view are both required at
        // revalidation. The direct history edit is a stale-boundary fixture,
        // not a supported source-bearing writer.
        {
            let connection = store.connection().unwrap();
            let current = crate::branch_in(&connection, &session.id, &branch.id)
                .unwrap()
                .head;
            connection
                .execute(
                    "UPDATE branches SET head=?1 WHERE id=?2",
                    params![branch.head, branch.id],
                )
                .unwrap();
            drop(connection);
            assert!(prepared.revalidate().is_err());
            let connection = store.connection().unwrap();
            connection
                .execute(
                    "UPDATE branches SET head=?1 WHERE id=?2",
                    params![current, branch.id],
                )
                .unwrap();
        }
        prepared.revalidate().unwrap();
        let creator = prepared.receipt.creator.clone();
        let boundary = prepared.boundary().clone();
        let inspected = prepared
            .inspect(|_, bindings, sources| {
                bindings
                    .iter()
                    .zip(&sources.sources)
                    .map(|(version, source)| {
                        let binding = &version.binding;
                        let identity = &source.prepared.descriptor.prepared_identity;
                        aw_agent_core::RecoveryInspection::completed(
                            aw_agent_core::SourceAnchor {
                                name: binding.name.clone(),
                                driver: binding.driver.clone(),
                                anchor_schema: 1,
                                source_ref: binding.source_ref.clone(),
                                access: binding.access,
                                checkpoint_policy: binding.checkpoint_policy,
                                identity: identity.clone(),
                                retention: format!("fixture:{identity}"),
                                fields: Vec::new(),
                            },
                            aw_agent_core::ExternalEvidence::immutable(
                                "fixture_version",
                                identity,
                            )?,
                        )
                    })
                    .collect()
            })
            .unwrap();
        // Revoke view after Store preflight, while the trusted external
        // verifier runs. The final transaction must recheck current ACLs.
        let rev = store
            .agent_public_revision(&actor, &session.id, &branch.id)
            .unwrap();
        assert!(inspected
            .publish::<std::convert::Infallible>(|_, _, _, _, evidence| {
                store.agent_access_set(&actor, &session.id, &branch.id, &viewer_ref, None, rev)?;
                Ok(evidence
                    .iter()
                    .cloned()
                    .map(aw_agent_core::SourcePublicationProof::Immutable)
                    .collect())
            })
            .is_err());
        assert!(store
            .checkpoint_inspect_capture(&viewer, "host:capture", |_, _, _| {
                panic!("revoked view must not disclose recovery descriptors")
            })
            .is_err());
        assert!(store
            .acquire_source_mutation_barrier(&set, "retry")
            .is_err());
        {
            let connection = store.connection().unwrap();
            let receipt = construction_receipt::lookup_in(
                &connection,
                ConstructionOperation::CheckpointCreate,
                &creator,
                "host:capture",
            )
            .unwrap()
            .unwrap();
            assert_eq!(receipt.state, PreparationState::Unknown);
            assert_eq!(receipt.capture_boundary, Some(boundary));
            let count: i64 = connection
                .query_row(
                    "SELECT count(*) FROM local_coordination_leases WHERE scope_kind='execution'
                 AND run_id=?1 AND state='hazard'",
                    [&candidate],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 2);
            assert_eq!(
                connection
                    .query_row("SELECT count(*) FROM checkpoints", [], |row| row
                        .get::<_, i64>(0))
                    .unwrap(),
                1
            );
        }
    }

    #[test]
    fn capture_recovery_reclaims_original_hazards_without_replaying() {
        use aw_agent_core::{
            ExternalEvidence, RecoveryInspection, RetainedSourceArtifact, SourceAccess,
            SourceAnchor, SourceBinding, SourceDriverCompatibility,
        };
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            Arc, Mutex,
        };

        struct Probe {
            store: Arc<Mutex<Option<crate::WeakSessionStore>>>,
            change_binding: Arc<AtomicBool>,
        }
        impl SourceDriverCompatibility for Probe {
            fn validate_retained(&self, artifact: RetainedSourceArtifact<'_>) -> Result<()> {
                let store = self
                    .store
                    .lock()
                    .unwrap()
                    .as_ref()
                    .and_then(|s| s.upgrade());
                if let Some(store) = store {
                    let conn = store
                        .inner
                        .conn
                        .try_lock()
                        .expect("capture validation held Store lock");
                    if let RetainedSourceArtifact::Recovery {
                        input: Some(aw_agent_core::SourceRecoveryInput::Binding(binding)),
                        ..
                    } = &artifact
                    {
                        if self.change_binding.swap(false, Ordering::SeqCst) {
                            assert_eq!(db(conn.execute(
                                "UPDATE sandbox_source_bindings_current SET binding_rev=binding_rev+1
                                 WHERE source_name=?1 AND source_ref=?2 AND materialization=?3",
                                params![binding.name.as_str(), binding.source_ref, binding.materialization],
                            ))?, 1);
                        }
                    }
                }
                crate::source_compatibility::Fixture(()).validate_retained(artifact)
            }
        }

        let temp = PrivateTemp(std::env::temp_dir().join(id("aw-capture-recovery").unwrap()));
        let actor = PrincipalId::new("internal:fixture:capture-recovery").unwrap();
        let driver = DriverKey::builtin("fixture-git").unwrap();
        let schema = SchemaSupport::new(1, 1).unwrap();
        let registry = SourceDriverRegistry::new();
        let probe = Arc::new(Mutex::new(None));
        let change_binding = Arc::new(AtomicBool::new(false));
        registry
            .register(
                driver.clone(),
                SourceDriverSchemas {
                    binding: schema,
                    anchor: schema,
                    recovery: schema,
                },
                Probe {
                    store: probe.clone(),
                    change_binding: change_binding.clone(),
                },
            )
            .unwrap();
        let limit = SourceSetLimit::new(2).unwrap();
        let store = SessionStore::open_with_sources(&temp.0, registry.clone(), limit).unwrap();
        let layout = crate::SessionBinding {
            working_directory: PathBuf::from("/tmp"),
            tool_root: PathBuf::from("/tmp"),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        };
        let (session, branch) = store
            .create(&actor, "capture recovery", layout.clone())
            .unwrap();
        let origin = AgentKey::new(&session.id, &branch.id);
        let reference = agent_owner::canonical_ref(&store.connection().unwrap(), origin).unwrap();
        let sandbox = store
            .agent_get(&actor, &reference)
            .unwrap()
            .sandbox_ref
            .unwrap();
        let project = reference.rsplit_once("/a:").unwrap().0;
        let bindings = ["code", "data"].map(|name| SourceBinding {
            name: SourceName::new(name).unwrap(),
            driver: driver.clone(),
            binding_schema: 1,
            source_ref: format!("fixture-source:{name}"),
            materialization: format!("fixture-materialization:{name}"),
            access: SourceAccess::ReadWrite,
            checkpoint_policy: CheckpointPolicy::Required,
        });
        let isolated = crate::SessionBinding {
            working_directory: PathBuf::from("/var/tmp"),
            tool_root: PathBuf::from("/var/tmp"),
            ..layout
        };
        let other = store
            .sandbox_create_fresh_with_sources(&actor, project, &isolated, &bindings)
            .unwrap()
            .canonical_ref;
        // Fixture only: attach the validated rows to the original Sandbox
        // without making two open Sandboxes own the same paths.
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE sandbox_source_bindings_current SET sandbox_id=?1 WHERE sandbox_id=?2",
                params![sandbox, other],
            )
            .unwrap();
        let bind_fixture = |store: &SessionStore, target: &str| {
            store.connection().unwrap().execute(
                "UPDATE agent_state_current SET sandbox_id=?1 WHERE session_id=?2 AND branch_id=?3",
                params![target, session.id, branch.id],
            ).unwrap();
        };
        *probe.lock().unwrap() = Some(store.downgrade());
        change_binding.store(true, Ordering::SeqCst);
        assert!(matches!(
            store.checkpoint_prepare_capture(
                &actor,
                &reference,
                CheckpointCaptureSelection::Auto,
                None,
                "host:recover",
                plan_fixture,
            ),
            Err(Error::Conflict(
                "checkpoint capture boundary changed during planning"
            ))
        ));
        let prepared = store
            .checkpoint_prepare_capture(
                &actor,
                &reference,
                CheckpointCaptureSelection::Auto,
                None,
                "host:recover",
                plan_fixture,
            )
            .unwrap();
        let receipt = prepared.receipt.clone();
        let candidate = prepared.checkpoint_id().to_owned();
        let set = prepared.boundary().mutation_set().unwrap();
        let original_owner = store.process_identity().unwrap().unwrap().process_id;
        assert!(store
            .checkpoint_inspect_capture(&actor, "host:recover", |_, _, _| {
                panic!("a live Prepared token cannot be stolen")
            })
            .is_err());
        // Model an effect whose response was lost. The test driver inspects
        // these exact operation-owned files, never creates them on retry.
        let marker = |name: &str| temp.0.join(format!("fixture-effect-{name}"));
        let write_effect = |source: &NamedPreparedSource| {
            std::fs::write(
                marker(source.name.as_str()),
                &source.prepared.descriptor.prepared_identity,
            )
            .unwrap();
        };
        write_effect(&prepared.sources().sources[0]);
        drop(prepared);
        *probe.lock().unwrap() = None;
        drop(store);

        let store = SessionStore::open(&temp.0).unwrap();
        use crate::SourceDependencyKind::{Binding, UnresolvedConstruction};
        use aw_agent_core::DriverArtifact;
        let dependencies = store.source_driver_dependencies(&driver).unwrap();
        assert_eq!(
            dependencies
                .iter()
                .map(|dep| (
                    dep.kind,
                    dep.pin.artifact,
                    dep.pin.schema_version,
                    dep.count
                ))
                .collect::<Vec<_>>(),
            [
                (Binding, DriverArtifact::Binding, 1, 2),
                (UnresolvedConstruction, DriverArtifact::Binding, 1, 2),
                (UnresolvedConstruction, DriverArtifact::Recovery, 1, 2),
            ]
        );
        assert!(dependencies.iter().all(|dep| {
            dep.pin.driver == driver
                && dep.compatibility == crate::SourceCompatibility::RecoveryRequired
        }));
        assert!(store
            .checkpoint_inspect_capture(&actor, "host:recover", |_, _, _| {
                panic!("unavailable recovery schema must refuse before inspection")
            })
            .is_err());
        drop(store);
        // Identical pin ranges, but this successor cannot inspect the
        // original recovery inputs. Do not consume the hazard or run it.
        struct NoRecovery;
        impl aw_agent_core::SourceDriverCompatibility for NoRecovery {
            fn validate_retained(
                &self,
                artifact: aw_agent_core::RetainedSourceArtifact<'_>,
            ) -> Result<()> {
                match artifact {
                    aw_agent_core::RetainedSourceArtifact::Binding(b) => b.validate(),
                    aw_agent_core::RetainedSourceArtifact::Recovery {
                        input: Some(aw_agent_core::SourceRecoveryInput::Binding(_)),
                        ..
                    } => Err(Error::Conflict("fixture recipe changed")),
                    _ => panic!("missing original capture input"),
                }
            }
        }
        let successor = SourceDriverRegistry::new();
        successor
            .register(
                driver.clone(),
                registry.list().unwrap()[0].schemas,
                NoRecovery,
            )
            .unwrap();
        let unused = successor
            .register(
                DriverKey::builtin("unused").unwrap(),
                registry.list().unwrap()[0].schemas,
                crate::source_compatibility::Fixture(()),
            )
            .unwrap();
        let mut store = SessionStore::open_with_sources(&temp.0, successor, limit).unwrap();
        // Same ID and count, different scope: never attribute by ID alone.
        {
            let mut c = store.connection().unwrap();
            let tx = db(c.transaction()).unwrap();
            assert_eq!(
                tx.execute(
                    "UPDATE local_coordination_leases SET scope_key='source-mutation:other'
                 WHERE scope_key=(SELECT min(scope_key) FROM local_coordination_leases
                                  WHERE run_id=?1 AND state='hazard')",
                    [&candidate],
                )
                .unwrap(),
                1
            );
            assert!(matches!(
                crate::source_barrier::require_independent_mutations_in(&tx, unused.driver()),
                Err(Error::Conflict(
                    "unresolved source mutation custody prevents registry maintenance"
                ))
            ));
            tx.rollback().unwrap();
        }
        // Original paired capture hazards pin their driver, not an unrelated
        // registration. Withdrawal cannot clear the refusal or consume custody.
        let rev = unused.registration_revision();
        assert_eq!(
            store.remove_source_driver(&unused, Some(rev)).unwrap(),
            rev + 1
        );
        for dep in store.source_driver_dependencies(&driver).unwrap() {
            assert_eq!(
                dep.compatibility,
                if dep.kind == crate::SourceDependencyKind::Binding {
                    crate::SourceCompatibility::Compatible
                } else {
                    crate::SourceCompatibility::RecoveryRequired
                }
            );
        }
        assert!(matches!(
            store.checkpoint_inspect_capture(&actor, "host:recover", |_, _, _| {
                panic!("incompatible driver reached recovery")
            }),
            Err(Error::Denied("SourceDriver refused retained artifact"))
        ));
        drop(store);
        let store = SessionStore::open_with_sources(&temp.0, registry.clone(), limit).unwrap();

        let inspect = |registry: &SourceDriverRegistryReader,
                       observed: &[VersionedSourceBinding],
                       sources: &PreparedSourceSet| {
            assert_eq!(sources, receipt.sources.as_ref().unwrap());
            assert_eq!(
                observed,
                receipt
                    .capture_boundary
                    .as_ref()
                    .unwrap()
                    .bindings
                    .as_slice()
            );
            assert_eq!(sources.prepare_id, candidate);
            observed
                .iter()
                .zip(&sources.sources)
                .map(|(binding, source)| {
                    registry.resolve(&source.prepared.descriptor.pin()?)?;
                    let Ok(version) = std::fs::read_to_string(marker(source.name.as_str())) else {
                        return Ok(RecoveryInspection::Unknown);
                    };
                    assert_eq!(version, source.prepared.descriptor.prepared_identity);
                    let binding = &binding.binding;
                    RecoveryInspection::completed(
                        SourceAnchor {
                            name: binding.name.clone(),
                            driver: binding.driver.clone(),
                            anchor_schema: 1,
                            source_ref: binding.source_ref.clone(),
                            access: binding.access,
                            checkpoint_policy: binding.checkpoint_policy,
                            identity: version.clone(),
                            retention: format!("fixture-retention:{version}"),
                            fields: Vec::new(),
                        },
                        if binding.name.as_str() == "data" {
                            ExternalEvidence::held_fence("fixture_provider", version)?
                        } else {
                            ExternalEvidence::immutable("fixture_version", version)?
                        },
                    )
                })
                .collect::<Result<Vec<_>>>()
        };
        // All claims survive restart, but an incomplete inspection cannot
        // publish or release even its successfully inspected member.
        assert!(store
            .checkpoint_inspect_capture(&actor, "host:recover", inspect)
            .is_err());
        {
            let connection = store.connection().unwrap();
            let current = construction_receipt::lookup_in(
                &connection,
                receipt.operation,
                &receipt.scope,
                &receipt.request_id,
            )
            .unwrap()
            .unwrap();
            assert_eq!(current.state, PreparationState::Unknown);
            assert_eq!(current.sources, receipt.sources);
            assert_eq!(current.capture_boundary, receipt.capture_boundary);
            let count: usize = connection
                .query_row(
                    "SELECT count(*) FROM local_coordination_leases WHERE scope_kind='execution'
                 AND run_id=?1 AND state='hazard' AND holder_process_id<>?2 AND generation>1",
                    params![candidate, original_owner],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 2);
        }
        assert!(store
            .acquire_source_mutation_barrier(&set, "another")
            .is_err());
        // A completed original effect becomes observable later. Inspection
        // still uses the original descriptor, with no new Prepared claim.
        write_effect(&receipt.sources.as_ref().unwrap().sources[1]);
        let inspected = store
            .checkpoint_inspect_capture(&actor, "host:recover", inspect)
            .unwrap();
        assert_eq!(inspected.checkpoint_id(), candidate);
        assert_eq!(inspected.source_set().anchors.len(), 2);
        assert_eq!(inspected.evidence().len(), 2);
        bind_fixture(&store, &other);
        assert!(
            inspected.revalidate().is_err(),
            "stale association cannot be published"
        );
        bind_fixture(&store, &sandbox);
        inspected.revalidate().unwrap();
        assert!(store
            .checkpoint_inspect_capture(&actor, "host:recover", |_, _, _| {
                panic!("live inspection barrier cannot be stolen")
            })
            .is_err());
        inspected.mark_unknown().unwrap();
        assert!(
            store
                .checkpoint_inspect_capture(&actor, "host:recover", |_, _, _| {
                    Ok(vec![
                        RecoveryInspection::NotStarted,
                        RecoveryInspection::NotStarted,
                    ])
                })
                .is_err(),
            "NotStarted is not permission to repeat effects"
        );
        assert!(
            store
                .checkpoint_inspect_capture(
                    &actor,
                    "host:recover",
                    |registry, bindings, sources| {
                        let mut results = inspect(registry, bindings, sources)?;
                        results.swap(0, 1);
                        Ok(results)
                    }
                )
                .is_err(),
            "wrong named anchor results cannot become publishable"
        );
        assert!(store
            .checkpoint_create_history_only(&actor, &reference, None, "host:recover")
            .is_err());
        {
            let connection = store.connection().unwrap();
            let count: usize = connection
                .query_row(
                    "SELECT count(*) FROM audit WHERE action='construction.preparation'
                 AND json_extract(data_json,'$.request_id')='host:recover'
                 AND json_extract(data_json,'$.state')='prepared'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 1);
            let count: usize = connection
                .query_row("SELECT count(*) FROM checkpoints", [], |row| row.get(0))
                .unwrap();
            assert_eq!(count, 0);
        }
        assert!(store
            .acquire_source_mutation_barrier(&set, "still-hazard")
            .is_err());

        // A saved provider handle is not an immutable publication proof.
        use aw_agent_core::{SourcePublicationFence, SourcePublicationProof};
        use std::sync::{RwLock, RwLockReadGuard};
        let inspected = store
            .checkpoint_inspect_capture(&actor, "host:recover", inspect)
            .unwrap();
        assert!(inspected
            .publish::<std::convert::Infallible>(|_, _, _, _, evidence| {
                Ok(evidence
                    .iter()
                    .cloned()
                    .map(SourcePublicationProof::Immutable)
                    .collect())
            })
            .is_err());

        // The fixture provider owns an actual live fence. Its destructor
        // observes the outcome while still holding the read guard, proving
        // the guard outlives the entire Store transaction.
        struct FixtureFence<'a> {
            evidence: ExternalEvidence,
            _guard: RwLockReadGuard<'a, ()>,
            provider: &'a RwLock<()>,
            store: &'a SessionStore,
            candidate: &'a str,
            committed: bool,
        }
        impl SourcePublicationFence for FixtureFence<'_> {
            fn evidence(&self) -> &ExternalEvidence {
                &self.evidence
            }
        }
        impl Drop for FixtureFence<'_> {
            fn drop(&mut self) {
                assert!(self.provider.try_write().is_err());
                let connection = self.store.connection().unwrap();
                let published: bool = connection
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM checkpoints WHERE checkpoint_id=?1)",
                        [self.candidate],
                        |row| row.get(0),
                    )
                    .unwrap();
                assert_eq!(published, self.committed);
                let fact: bool = connection.query_row(
                    "SELECT EXISTS(SELECT 1 FROM commit_log WHERE kind='checkpoint.created' AND entity_id=?1)",
                    [self.candidate], |row| row.get(0),
                ).unwrap();
                assert_eq!(fact, self.committed);
            }
        }
        let provider = RwLock::new(());
        let verify = |committed| {
            let store = &store;
            let set = &set;
            let receipt = &receipt;
            let provider = &provider;
            let candidate = &candidate;
            move |registry: &SourceDriverRegistryReader,
                  observed: &[VersionedSourceBinding],
                  sources: &PreparedSourceSet,
                  anchors: &aw_agent_core::SourceSet,
                  evidence: &[ExternalEvidence]| {
                assert_eq!(sources, receipt.sources.as_ref().unwrap());
                assert!(store
                    .acquire_source_mutation_barrier(set, "during-verify")
                    .is_err());
                let inspected = inspect(registry, observed, sources)?;
                assert_eq!(inspected.len(), anchors.anchors.len());
                let mut proofs = Vec::new();
                for ((current, anchor), expected) in
                    inspected.into_iter().zip(&anchors.anchors).zip(evidence)
                {
                    let RecoveryInspection::Completed {
                        result,
                        evidence: actual,
                    } = current
                    else {
                        return Err(Error::Conflict("fixture retention disappeared"));
                    };
                    assert_eq!(&result, anchor);
                    assert_eq!(&actual, expected);
                    proofs.push(match actual {
                        ExternalEvidence::Immutable { .. } => {
                            SourcePublicationProof::Immutable(actual)
                        }
                        ExternalEvidence::HeldFence { .. } => {
                            SourcePublicationProof::Held(FixtureFence {
                                evidence: actual,
                                _guard: provider.read().unwrap(),
                                provider,
                                store,
                                candidate,
                                committed,
                            })
                        }
                    });
                }
                Ok(proofs)
            }
        };

        // Force a real failure after the checkpoint row and first anchor
        // have been inserted. The whole transaction, including provenance,
        // must roll back; the original receipt remains recoverable.
        {
            let connection = store.connection().unwrap();
            connection.execute_batch(
                "CREATE TEMP TRIGGER fixture_fail_checkpoint BEFORE INSERT ON checkpoint_sources
                 WHEN NEW.source_name='data'
                 BEGIN SELECT RAISE(ABORT,'fixture publication failure'); END;"
            ).unwrap();
        }
        let inspected = store
            .checkpoint_inspect_capture(&actor, "host:recover", inspect)
            .unwrap();
        assert!(inspected.publish(verify(false)).is_err());
        {
            let connection = store.connection().unwrap();
            connection
                .execute_batch("DROP TRIGGER fixture_fail_checkpoint")
                .unwrap();
            assert_eq!(
                connection
                    .query_row("SELECT count(*) FROM checkpoint_sources", [], |row| row
                        .get::<_, usize>(
                        0
                    ))
                    .unwrap(),
                0
            );
            let current = construction_receipt::lookup_in(
                &connection,
                receipt.operation,
                &receipt.scope,
                &receipt.request_id,
            )
            .unwrap()
            .unwrap();
            assert_eq!(current.state, PreparationState::Unknown);
            assert_eq!(current.sources, receipt.sources);
        }

        let before_rev = store
            .agent_public_revision(&actor, &session.id, &branch.id)
            .unwrap();
        *probe.lock().unwrap() = Some(store.downgrade());
        let inspected = store
            .checkpoint_inspect_capture(&actor, "host:recover", inspect)
            .unwrap();
        inspected.revalidate().unwrap();
        let snapshot = inspected.publish(verify(true)).unwrap();
        *probe.lock().unwrap() = None;
        assert_eq!(snapshot.id, candidate);
        assert_eq!(
            snapshot.history_base_id,
            receipt.capture_boundary.as_ref().unwrap().history_base_id
        );
        assert_eq!(snapshot.source_coverage, SourceCoverage::AutoAllRequired);
        assert_eq!(snapshot.sources.len(), 2);
        assert_eq!(
            store
                .agent_public_revision(&actor, &session.id, &branch.id)
                .unwrap(),
            before_rev
        );
        assert!(provider.try_write().is_ok());
        let replay = store
            .checkpoint_replay_capture(
                &actor,
                &reference,
                CheckpointCaptureSelection::Auto,
                None,
                "host:recover",
            )
            .unwrap();
        assert_eq!(replay, Some(snapshot));
        assert!(store
            .checkpoint_replay_capture(
                &actor,
                &reference,
                CheckpointCaptureSelection::Auto,
                Some("changed"),
                "host:recover"
            )
            .is_err());
        assert!(store
            .checkpoint_inspect_capture(&actor, "host:recover", |_, _, _| panic!(
                "applied receipt cannot inspect again"
            ))
            .is_err());
        {
            let connection = store.connection().unwrap();
            let current = construction_receipt::lookup_in(
                &connection,
                receipt.operation,
                &receipt.scope,
                &receipt.request_id,
            )
            .unwrap()
            .unwrap();
            assert_eq!(current.state, PreparationState::Applied);
            assert_eq!(current.result_ref.as_deref(), Some(candidate.as_str()));
            assert_eq!(connection.query_row(
                "SELECT count(*) FROM local_coordination_leases WHERE scope_kind='execution' AND run_id=?1 AND state='released'",
                [&candidate], |row| row.get::<_, usize>(0),
            ).unwrap(), 2);
        }
        store
            .acquire_source_mutation_barrier(&set, "after-publication")
            .unwrap()
            .settle(crate::SourceMutationOutcome::Settled)
            .unwrap();

        assert!(store
            .checkpoint_abandon_capture::<()>(&actor, "host:recover", |_, _, _| panic!(
                "Applied checkpoint must remain retained"
            ))
            .is_err());
        let abandoned = store
            .checkpoint_prepare_capture(
                &actor,
                &reference,
                CheckpointCaptureSelection::Auto,
                None,
                "host:abandon",
                plan_fixture,
            )
            .unwrap();
        let abandoned_id = abandoned.checkpoint_id().to_owned();
        let abandoned_sources = abandoned.sources().clone();
        let paths: Vec<_> = abandoned_sources
            .sources
            .iter()
            .map(|source| {
                temp.0
                    .join(format!("abandoned-{abandoned_id}-{}", source.name.as_str()))
            })
            .collect();
        for path in &paths {
            std::fs::write(path, b"private candidate").unwrap();
        }
        assert!(abandoned
            .abandon::<()>(|_, _, sources| {
                assert_eq!(sources, &abandoned_sources);
                assert!(store
                    .acquire_source_mutation_barrier(&set, "while-abandoning")
                    .is_err());
                std::fs::remove_file(&paths[0])?;
                Err(Error::Conflict("fixture interruption during cleanup"))
            })
            .is_err());
        assert!(!paths[0].exists() && paths[1].is_file());
        assert!(store
            .checkpoint_get_metadata(&actor, &abandoned_id)
            .is_err());
        assert!(store
            .acquire_source_mutation_barrier(&set, "still-abandoned")
            .is_err());
        drop(store);
        let missing = SessionStore::open(&temp.0).unwrap();
        assert!(missing
            .checkpoint_abandon_capture::<()>(&actor, "host:abandon", |_, _, _| panic!(
                "missing driver must retain original custody"
            ))
            .is_err());
        drop(missing);
        let store =
            SessionStore::open_with_sources(&temp.0, registry, SourceSetLimit::new(1).unwrap())
                .unwrap();
        store
            .checkpoint_abandon_capture(&actor, "host:abandon", |_, _, sources| {
                assert_eq!(sources, &abandoned_sources);
                assert!(!paths[0].exists());
                std::fs::remove_file(&paths[1])?;
                Ok(())
            })
            .unwrap();
        store
            .checkpoint_abandon_capture::<()>(&actor, "host:abandon", |_, _, _| {
                panic!("terminal cleanup must not repeat")
            })
            .unwrap();
        assert!(store
            .checkpoint_replay_capture(
                &actor,
                &reference,
                CheckpointCaptureSelection::Auto,
                None,
                "host:abandon",
            )
            .is_err());
        assert!(store
            .checkpoint_get_metadata(&actor, &abandoned_id)
            .is_err());
        assert!(store.checkpoint_get_metadata(&actor, &candidate).is_ok());
        {
            let connection = store.connection().unwrap();
            let rejected = construction_receipt::lookup_in(
                &connection,
                receipt.operation,
                &receipt.scope,
                "host:abandon",
            )
            .unwrap()
            .unwrap();
            assert_eq!(rejected.state, PreparationState::Rejected);
            assert_eq!(rejected.sources.as_ref(), Some(&abandoned_sources));
            assert_eq!(connection.query_row(
                "SELECT count(*) FROM local_coordination_leases WHERE run_id=?1 AND state='released'",
                [&abandoned_id], |row| row.get::<_, usize>(0),
            ).unwrap(), 2);
        }
    }
}
