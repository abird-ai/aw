//! Original side/title intent and settlement, retained in the immutable commit log.
use super::*;
use aw_agent_core::{
    AuxiliaryInput, AuxiliaryJournal, AuxiliaryKind, AuxiliaryResult, CompletionMeta,
    HarnessExecutionPin, HarnessExecutionScope, InvocationPurpose,
};
use serde::{Deserialize, Serialize};

/// Private inspection of one original auxiliary admission and factual settlement.
/// Absence means historical uncaptured admission; a missing harness is explicit fixed-host use.
#[derive(Clone, Debug)]
pub struct AuxiliaryHarnessAdmission {
    pub kind: AuxiliaryKind,
    pub harness: Option<HarnessBinding>,
    pub outcome: Option<Outcome>,
    pub meta: Option<CompletionMeta>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct AuxiliaryJournalHandle {
    store: SessionStore,
    actor: PrincipalId,
    session: String,
    branch: String,
    operation: Arc<Mutex<Option<Arc<Admission>>>>,
    foreground: Option<Arc<ForegroundSource>>,
    title: Option<Arc<TitleEdit>>,
}

struct TitleEdit {
    reference: String,
    rev: u64,
    writer_epoch: u64,
}

struct ForegroundSource {
    branch: BranchInfo,
    turn: u64,
    identity: InvocationIdentity,
}

// Live source fence only. Restart settles the durable intent; it never resumes this callback.
struct Admission {
    id: String,
    branch: SourceBranch,
}

#[derive(PartialEq, Eq)]
struct SourceBranch {
    id: String,
    head: String,
    revision: u64,
}

impl Admission {
    fn require_source(&self, current: &SourceBranch) -> Result<()> {
        if self.branch != *current {
            return Err(Error::Conflict("auxiliary source context changed"));
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Started {
    schema: u32,
    sync_scope: Option<String>,
    session_id: String,
    operation_id: String,
    branch_id: String,
    agent_ref: String,
    actor_user_id: String,
    kind: AuxiliaryKind,
    input_sha256: String,
    identity: InvocationIdentity,
    owner_process_id: Option<String>,
    owner_store_generation: Option<u64>,
    native_harness: Option<HarnessExecutionPin>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Finished {
    schema: u32,
    sync_scope: Option<String>,
    session_id: String,
    operation_id: String,
    branch_id: String,
    kind: AuxiliaryKind,
    outcome: Outcome,
    output_sha256: Option<String>,
    metadata: Option<CompletionMeta>,
    error: Option<String>,
    interrupted: bool,
}

struct Fact {
    session: String,
    actor: PrincipalId,
    body: serde_json::Value,
}

fn fact_in(c: &Connection, operation: &str, kind: &str) -> Result<Option<Fact>> {
    if operation.is_empty() || operation.len() > 160 || !operation.is_ascii() {
        return Err(Error::Denied("invalid auxiliary operation identity"));
    }
    let mut q = db(c.prepare_cached(
        "SELECT store_id,entity_id,actor,payload_json FROM commit_log
         WHERE entity_type='session' AND kind IN ('auxiliary.started','auxiliary.finished')
           AND json_extract(payload_json,'$.operation_id')=?1 AND kind=?2
         LIMIT 2",
    ))?;
    let mut rows = db(q.query_map(params![operation, kind], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<String>>(2)?,
            r.get::<_, String>(3)?,
        ))
    }))?;
    let Some((store, session, actor, body)) = db(rows.next().transpose())? else {
        return Ok(None);
    };
    if db(rows.next().transpose())?.is_some() {
        return Err(Error::Storage("duplicate original auxiliary fact"));
    }
    if store != crate::store_scope::StoreId::load(c)?.as_str() {
        return Err(Error::Storage("auxiliary fact belongs to another Store"));
    }
    let body: serde_json::Value = decode(&body)?;
    if body["operation_id"].as_str() != Some(operation)
        || body["session_id"].as_str() != Some(session.as_str())
    {
        return Err(Error::Storage("auxiliary fact identity differs"));
    }
    Ok(Some(Fact {
        session,
        actor: PrincipalId::new(actor.ok_or(Error::Storage("auxiliary fact actor missing"))?)?,
        body,
    }))
}

fn started_in(c: &Connection, operation: &str) -> Result<(Fact, Option<Started>)> {
    let fact = fact_in(c, operation, "auxiliary.started")?
        .ok_or(Error::Denied("auxiliary operation unavailable"))?;
    if fact.body.get("schema").is_none() {
        return Ok((fact, None));
    }
    if fact.body.get("native_harness").is_none()
        || fact.body.get("owner_process_id").is_none()
        || fact.body.get("owner_store_generation").is_none()
    {
        return Err(Error::Storage("incomplete auxiliary admission fact"));
    }
    let started = Started::deserialize(&fact.body)
        .map_err(|_| Error::Storage("invalid auxiliary admission fact"))?;
    if started.schema != 1
        || started.identity.actor != fact.actor
        || started.owner_process_id.is_some() != started.owner_store_generation.is_some()
        || started.owner_store_generation == Some(0)
        || started.sync_scope.as_deref() != started.native_harness.as_ref().map(|_| "local")
        || started.agent_ref
            != crate::agent_owner::canonical_ref(
                c,
                crate::agent_owner::AgentKey::new(&started.session_id, &started.branch_id),
            )?
    {
        return Err(Error::Storage("auxiliary admission identity differs"));
    }
    if let Some(pin) = &started.native_harness {
        pin.validate()?;
    }
    Ok((fact, Some(started)))
}

fn finished_in(c: &Connection, started: &Started) -> Result<Option<Finished>> {
    let Some(fact) = fact_in(c, &started.operation_id, "auxiliary.finished")? else {
        return Ok(None);
    };
    let finished: Finished = serde_json::from_value(fact.body)
        .map_err(|_| Error::Storage("invalid auxiliary settlement fact"))?;
    if finished.schema != 1
        || fact.actor != started.identity.actor
        || finished.session_id != started.session_id
        || finished.operation_id != started.operation_id
        || finished.branch_id != started.branch_id
        || finished.kind != started.kind
        || finished.sync_scope != started.sync_scope
    {
        return Err(Error::Storage(
            "auxiliary settlement differs from admission",
        ));
    }
    Ok(Some(finished))
}

fn retained_harness_in(
    c: &Connection,
    actor: &PrincipalId,
    started: &Started,
) -> Result<Option<HarnessBinding>> {
    let constraint = started
        .native_harness
        .as_ref()
        .map_or(crate::harness_binding::HarnessConstraint::Unbound, |pin| {
            crate::harness_binding::HarnessConstraint::Exact(pin.clone())
        });
    let binding = crate::harness_binding::authorize_constraint_in(
        c,
        actor,
        &started.session_id,
        &started.branch_id,
        &constraint,
    )?;
    if binding
        .as_ref()
        .is_some_and(|b| b.agent_ref != started.agent_ref)
    {
        return Err(Error::Storage("auxiliary canonical Agent differs"));
    }
    Ok(binding)
}

impl SessionStore {
    /// Inspect the original private attempt under current Session and candidate authority.
    /// This never substitutes today's desired harness for the retained admission.
    pub fn auxiliary_harness_admission(
        &self,
        actor: &PrincipalId,
        operation_id: &str,
    ) -> Result<Option<AuxiliaryHarnessAdmission>> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let (fact, started) = started_in(&tx, operation_id)?;
        context::authorize_tree(&tx, &fact.session, actor)?;
        let Some(started) = started else {
            if !same_user(&tx, actor, &fact.actor)? {
                return Err(Error::Denied("auxiliary operation unavailable"));
            }
            db(tx.commit())?;
            return Ok(None);
        };
        if user_for_principal(&tx, actor)?.as_deref() != Some(&started.actor_user_id) {
            return Err(Error::Denied("auxiliary operation unavailable"));
        }
        let harness = retained_harness_in(&tx, actor, &started)?;
        let finished = finished_in(&tx, &started)?;
        let result = AuxiliaryHarnessAdmission {
            kind: started.kind,
            harness,
            outcome: finished.as_ref().map(|f| f.outcome),
            meta: finished.as_ref().and_then(|f| f.metadata.clone()),
            error: finished.and_then(|f| f.error),
        };
        db(tx.commit())?;
        Ok(Some(result))
    }
}

impl AuxiliaryJournalHandle {
    pub fn new(
        store: SessionStore,
        actor: PrincipalId,
        session: impl Into<String>,
        branch: impl Into<String>,
    ) -> Self {
        Self {
            store,
            actor,
            session: session.into(),
            branch: branch.into(),
            operation: Arc::new(Mutex::new(None)),
            foreground: None,
            title: None,
        }
    }

    /// Fence a paid title request intended for an exact Agent edit. A
    /// later CAS failure must not prevent factual provider settlement.
    pub fn for_agent_title(
        handle: &SessionHandle,
        reference: &str,
        rev: u64,
        writer_epoch: u64,
    ) -> Result<Self> {
        let mut journal = Self::new(
            handle.store(),
            handle.auxiliary_owner()?.clone(),
            handle.session_id(),
            handle.branch()?.name,
        );
        journal.title = Some(Arc::new(TitleEdit {
            reference: reference.to_owned(),
            rev,
            writer_epoch,
        }));
        Ok(journal)
    }

    /// Capture the original journal cursor without reading history. Admission
    /// rechecks this source in its transaction. Call validate_source for display.
    pub fn for_active_turn(
        handle: &SessionHandle,
        turn: u64,
        identity: &InvocationIdentity,
    ) -> Result<Self> {
        let owner = handle.auxiliary_owner()?;
        if owner != &identity.actor {
            return Err(Error::Denied("side question requires the foreground owner"));
        }
        let branch = handle.branch()?;
        if branch.active_run.is_none() {
            return Err(Error::Conflict("original foreground Turn is not active"));
        }
        let mut journal = Self::new(
            handle.store(),
            owner.clone(),
            handle.session_id(),
            &branch.name,
        );
        journal.foreground = Some(Arc::new(ForegroundSource {
            branch,
            turn,
            identity: identity.clone(),
        }));
        Ok(journal)
    }

    /// A separate paid attempt on the same pinned source, with fresh operation custody.
    pub fn new_attempt(&self) -> Self {
        Self {
            operation: Arc::default(),
            ..self.clone()
        }
    }

    fn require_foreground_in(
        &self,
        c: &Connection,
        source: &ForegroundSource,
        foreground_prompt: Option<&str>,
    ) -> Result<()> {
        crate::actor_admission::authorize_input_options(c, &self.session, &self.actor)?;
        if session_imported_in(c, &self.session)? {
            return Err(Error::Denied(
                "side question requires an owned native Session",
            ));
        }
        let branch = &source.branch;
        let mut query = db(c.prepare_cached(
            "SELECT r.identity_json,r.produced_from_writer_epoch FROM runs r
             JOIN branches b ON b.active_run=r.id AND b.id=r.branch_id AND b.session_id=r.session_id
             WHERE r.id=?1 AND r.session_id=?2 AND b.id=?3 AND r.turn_id=?4 AND r.status='running'
               AND b.head=r.prompt_node AND b.head=?5 AND b.revision=?6 AND b.name=?7
               AND (?8 IS NULL OR EXISTS(SELECT 1 FROM nodes n WHERE n.id=r.prompt_node
                    AND n.session_id=r.session_id AND n.kind='prompt' AND json_extract(n.payload,'$.prompt')=?8))",
        ))?;
        let fact: Option<(String, u64)> = db(query
            .query_row(
                params![
                    branch.active_run,
                    self.session,
                    branch.id,
                    source.turn,
                    branch.head,
                    branch.revision,
                    self.branch,
                    foreground_prompt
                ],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional())?;
        let (identity, epoch) = fact.ok_or(Error::Conflict(
            "original foreground Turn has ended or changed",
        ))?;
        if decode::<InvocationIdentity>(&identity)? != source.identity {
            return Err(Error::Denied("foreground provider identity differs"));
        }
        workspace_writer::verify_writer_epoch_for_session(c, &self.session, epoch)?;
        resources::project::require_active_agent_project(
            c,
            agent_owner::AgentKey::new(&self.session, &branch.id),
        )
    }

    /// Recheck authority before disclosing a live cached answer.
    pub fn validate_source(&self) -> Result<()> {
        let source = self
            .foreground
            .as_ref()
            .ok_or(Error::Conflict("no foreground Turn source"))?;
        let mut c = self.store.connection()?;
        let tx = db(c.transaction())?;
        self.require_foreground_in(&tx, source, None)?;
        context::authorize_model_context_with_source(
            &tx,
            &self.session,
            &source.branch,
            &source.identity,
            crate::SessionParticipationAction::Submit,
            None,
            context::ModelContextScope::Admitted,
        )?;
        db(tx.commit())
    }

    fn authorized_branch_in(&self, c: &Connection) -> Result<SourceBranch> {
        if let Some(source) = &self.foreground {
            self.require_foreground_in(c, source, None)?;
            let branch = &source.branch;
            return Ok(SourceBranch {
                id: branch.id.clone(),
                head: branch.head.clone(),
                revision: branch.revision,
            });
        }
        context::authorize_tree(c, &self.session, &self.actor)?;
        let mut query = db(c.prepare_cached(
            "SELECT id,head,revision FROM branches WHERE session_id=?1 AND name=?2",
        ))?;
        let branch = db(query
            .query_row(params![self.session, self.branch], |row| {
                Ok(SourceBranch {
                    id: row.get(0)?,
                    head: row.get(1)?,
                    revision: row.get(2)?,
                })
            })
            .optional())?
        .ok_or(Error::Denied(
            "auxiliary inference branch is unavailable or not permitted",
        ))?;
        resources::project::require_active_agent_project(
            c,
            agent_owner::AgentKey::new(&self.session, &branch.id),
        )?;
        Ok(branch)
    }

    fn authorize_in(
        &self,
        c: &Connection,
        input: &AuxiliaryInput,
        identity: &InvocationIdentity,
        harness: Option<&HarnessExecutionScope>,
        operation: Option<&Admission>,
        invocation: Option<&InvocationContext>,
    ) -> Result<SourceBranch> {
        input.validate()?;
        if identity.actor != self.actor {
            return Err(Error::Denied(
                "auxiliary inference identity does not match the active Session actor",
            ));
        }
        if let Some(source) = &self.foreground {
            if &source.identity != identity {
                return Err(Error::Denied(
                    "auxiliary selection differs from original foreground provider",
                ));
            }
        }
        let source = self.authorized_branch_in(c)?;
        let branch = source.id.as_str();
        let key = agent_owner::AgentKey::new(&self.session, branch);
        if let Some(edit) = &self.title {
            if input.kind != AuxiliaryKind::Title
                || agent_owner::canonical_ref(c, key)? != edit.reference
            {
                return Err(Error::Denied(
                    "title request differs from the selected Agent",
                ));
            }
            SessionStore::require_title_editor_in(c, &self.actor, key)?
                .require_epoch(edit.writer_epoch)?;
            // Once admitted, a concurrent rename must not erase a paid
            // answer. The caller publishes only by CAS on the original rev.
            if operation.is_none() && agent_owner::revision(c, key)? != edit.rev {
                return Err(Error::Conflict("stale Agent revision"));
            }
        }
        let admitted = if let Some(admission) = operation {
            admission.require_source(&source)?;
            let operation = &admission.id;
            let (_, started) = started_in(c, operation)?;
            let started = started.ok_or(Error::Storage("active auxiliary admission missing"))?;
            if started.session_id != self.session
                || started.branch_id != branch
                || &started.identity != identity
                || user_for_principal(c, &self.actor)?.as_deref()
                    != Some(started.actor_user_id.as_str())
                || started.kind != input.kind
                || started.input_sha256 != input.digest()?
                || started.native_harness.as_ref() != harness.map(HarnessExecutionScope::pin)
            {
                return Err(Error::Denied(
                    "auxiliary input, identity or native admission changed",
                ));
            }
            if let Some(invocation) = invocation {
                if invocation.turn_id != 0
                    || invocation.ordinal != 1
                    || !invocation.scope.as_ref().is_some_and(|scope| {
                        scope.session_id == started.session_id
                            && scope.branch_id == started.branch_id
                    })
                    || !matches!(&invocation.purpose, InvocationPurpose::Auxiliary {
                        operation_id, input_sha256, auxiliary_kind,
                    } if operation_id == operation && input_sha256 == &started.input_sha256
                        && auxiliary_kind == started.kind.label())
                {
                    return Err(Error::Denied(
                        "auxiliary invocation differs from original admission",
                    ));
                }
            }
            if finished_in(c, &started)?.is_some() {
                return Err(Error::Conflict("auxiliary operation already settled"));
            }
            invocation.and(started.native_harness)
        } else {
            if invocation.is_some() {
                return Err(Error::Denied("auxiliary journal has no admitted operation"));
            }
            None
        };
        if let Some(scope) = harness {
            crate::harness_binding::require_native_scope_in(
                c,
                &self.actor,
                key,
                scope,
                admitted.as_ref(),
            )?;
        }
        Ok(source)
    }

    fn authorize_sync(
        &self,
        input: &AuxiliaryInput,
        identity: &InvocationIdentity,
        harness: Option<&HarnessExecutionScope>,
        invocation: Option<&InvocationContext>,
    ) -> Result<()> {
        let operation = self
            .operation
            .lock()
            .map_err(|_| Error::Storage("auxiliary journal unavailable"))?
            .clone();
        let mut c = self.store.connection()?;
        let tx = db(c.transaction())?;
        self.authorize_in(
            &tx,
            input,
            identity,
            harness,
            operation.as_deref(),
            invocation,
        )?;
        db(tx.commit())?;
        Ok(())
    }

    fn begin_sync(
        &self,
        input: &AuxiliaryInput,
        identity: &InvocationIdentity,
        harness: Option<&HarnessExecutionScope>,
    ) -> Result<InvocationContext> {
        let mut active = self
            .operation
            .lock()
            .map_err(|_| Error::Storage("auxiliary journal unavailable"))?;
        if active.is_some() {
            return Err(Error::Conflict(
                "auxiliary journal already admitted an operation",
            ));
        }
        let process = self.store.process_identity()?;
        let mut c = self.store.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let source = self.authorize_in(&tx, input, identity, harness, None, None)?;
        self.store.require_unmetered_model_allowed()?;
        let branch = &source.id;
        let operation_id = id("aux")?;
        let digest = input.digest()?;
        let started = Started {
            schema: 1,
            sync_scope: harness.map(|_| "local".into()),
            session_id: self.session.clone(),
            operation_id: operation_id.clone(),
            branch_id: branch.clone(),
            agent_ref: crate::agent_owner::canonical_ref(
                &tx,
                crate::agent_owner::AgentKey::new(&self.session, branch),
            )?,
            actor_user_id: ensure_user_for_principal(&tx, &self.actor)?,
            kind: input.kind,
            input_sha256: digest.clone(),
            identity: identity.clone(),
            owner_process_id: process.as_ref().map(|p| p.process_id.clone()),
            owner_store_generation: process.as_ref().map(|p| p.store_generation),
            native_harness: harness.map(|scope| scope.pin().clone()),
        };
        durability::commit_event(
            &tx,
            &durability::tx_id()?,
            "auxiliary.started",
            "session",
            &self.session,
            Some(&self.actor),
            serde_json::to_value(&started)
                .map_err(|_| Error::Storage("auxiliary admission encoding"))?,
        )?;
        db(tx.commit())?;
        *active = Some(Arc::new(Admission {
            id: started.operation_id,
            branch: source,
        }));
        Ok(InvocationContext {
            purpose: InvocationPurpose::Auxiliary {
                operation_id,
                input_sha256: digest,
                auxiliary_kind: input.kind.label().into(),
            },
            scope: Some(aw_agent_core::InvocationScope {
                session_id: started.session_id,
                branch_id: started.branch_id,
            }),
            turn_id: 0,
            ordinal: 1,
            identity: started.identity,
        })
    }

    fn finish_sync(&self, result: &AuxiliaryResult) -> Result<()> {
        let expected = self
            .operation
            .lock()
            .map_err(|_| Error::Storage("auxiliary journal unavailable"))?
            .clone()
            .ok_or(Error::Conflict("auxiliary operation was never started"))?;
        if expected.id != result.operation_id {
            return Err(Error::Conflict(
                "auxiliary settlement does not match original operation",
            ));
        }
        let mut c = self.store.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (_, started) = started_in(&tx, &expected.id)?;
        let started = started.ok_or(Error::Storage("original auxiliary admission missing"))?;
        if started.identity.actor != self.actor
            || started.session_id != self.session
            || result.kind != started.kind
        {
            return Err(Error::Conflict("auxiliary settlement identity differs"));
        }
        if finished_in(&tx, &started)?.is_some() {
            return Err(Error::Conflict("auxiliary operation already settled"));
        }
        // Factual provider metadata must settle even when its output can no longer be disclosed.
        let authority = self.authorized_branch_in(&tx).and_then(|source| {
            expected.require_source(&source)?;
            if user_for_principal(&tx, &self.actor)?.as_deref()
                != Some(started.actor_user_id.as_str())
            {
                return Err(Error::Denied("auxiliary original actor ownership changed"));
            }
            if started.native_harness.is_some() {
                crate::harness_binding::require_open_admission_in(
                    &tx,
                    &self.session,
                    &started.branch_id,
                )?;
            }
            retained_harness_in(&tx, &self.actor, &started).map(|_| ())
        });
        let withheld = result.outcome == Outcome::Completed && authority.is_err();
        let error = if withheld {
            Some("auxiliary output withheld: Session, source or harness authority changed".into())
        } else {
            result.error.clone()
        };
        let finished = Finished {
            schema: 1,
            sync_scope: started.sync_scope.clone(),
            session_id: self.session.clone(),
            operation_id: started.operation_id,
            branch_id: started.branch_id,
            kind: result.kind,
            outcome: if withheld {
                Outcome::Failed
            } else {
                result.outcome
            },
            output_sha256: (!withheld && !result.text.is_empty())
                .then(|| format!("{:x}", Sha256::digest(result.text.as_bytes()))),
            metadata: result.meta.clone(),
            error,
            interrupted: false,
        };
        durability::commit_event(
            &tx,
            &durability::tx_id()?,
            "auxiliary.finished",
            "session",
            &self.session,
            Some(&self.actor),
            serde_json::to_value(finished)
                .map_err(|_| Error::Storage("auxiliary settlement encoding"))?,
        )?;
        db(tx.commit())?;
        if withheld {
            return Err(Error::Denied(
                "auxiliary output authority changed; factual attempt settled",
            ));
        }
        Ok(())
    }
}

impl AuxiliaryJournal for AuxiliaryJournalHandle {
    fn authorize_foreground<'a>(
        &'a self,
        scope: &'a aw_agent_core::InvocationScope,
        turn: u64,
        prompt: &'a str,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            let source = self.foreground.as_ref().ok_or(Error::Denied(
                "auxiliary journal has no active foreground source",
            ))?;
            if scope.session_id != self.session
                || scope.branch_id != source.branch.id
                || turn != source.turn
                || identity != &source.identity
            {
                return Err(Error::Denied(
                    "auxiliary source differs from foreground Turn",
                ));
            }
            let mut c = self.store.connection()?;
            let tx = db(c.transaction())?;
            self.require_foreground_in(&tx, source, Some(prompt))?;
            db(tx.commit())
        })
    }

    fn authorize<'a>(
        &'a self,
        input: &'a AuxiliaryInput,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, ()> {
        self.authorize_with_harness(input, identity, None)
    }

    fn authorize_with_harness<'a>(
        &'a self,
        input: &'a AuxiliaryInput,
        identity: &'a InvocationIdentity,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> JournalFuture<'a, ()> {
        Box::pin(async move { self.authorize_sync(input, identity, harness, None) })
    }

    fn revalidate_started<'a>(
        &'a self,
        input: &'a AuxiliaryInput,
        invocation: &'a InvocationContext,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> JournalFuture<'a, Option<AuxiliaryKind>> {
        Box::pin(async move {
            self.authorize_sync(input, &invocation.identity, harness, Some(invocation))?;
            Ok(Some(input.kind))
        })
    }

    fn begin<'a>(
        &'a self,
        input: &'a AuxiliaryInput,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, InvocationContext> {
        self.begin_with_harness(input, identity, None)
    }

    fn begin_with_harness<'a>(
        &'a self,
        input: &'a AuxiliaryInput,
        identity: &'a InvocationIdentity,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> JournalFuture<'a, InvocationContext> {
        Box::pin(async move { self.begin_sync(input, identity, harness) })
    }

    fn finish<'a>(&'a self, result: &'a AuxiliaryResult) -> JournalFuture<'a, ()> {
        Box::pin(async move { self.finish_sync(result) })
    }
}

pub(super) const PENDING_ON_BRANCH: &str =
    "SELECT json_extract(s.payload_json,'$.operation_id') FROM commit_log s
    WHERE s.entity_type='session' AND s.kind='auxiliary.started'
      AND s.entity_id=?1 AND json_extract(s.payload_json,'$.branch_id')=?2
      AND NOT EXISTS(
        SELECT 1 FROM commit_log f
        WHERE f.entity_type='session'
          AND f.kind IN ('auxiliary.started','auxiliary.finished')
          AND f.kind='auxiliary.finished'
          AND f.entity_id=s.entity_id AND f.store_id=s.store_id AND f.actor=s.actor
          AND json_extract(f.payload_json,'$.operation_id')=
              json_extract(s.payload_json,'$.operation_id'))";

/// Only a tool-free native call admitted on the revision being replaced can overlap.
/// True when publication would overlap an admitted operation on the replaced pin.
pub(crate) fn require_change_boundary_in(
    c: &Connection,
    session: &str,
    branch: &str,
    replacing: Option<&HarnessExecutionPin>,
) -> Result<bool> {
    let mut pending = db(c.prepare(PENDING_ON_BRANCH))?;
    let mut rows = db(pending.query(params![session, branch]))?;
    let mut overlaps = false;
    while let Some(row) = db(rows.next())? {
        if let Some(pin) = replacing {
            let operation: String = db(row.get(0))?;
            let (_, started) = started_in(c, &operation)?;
            if started.and_then(|s| s.native_harness).as_ref() == Some(pin) {
                overlaps = true;
                continue;
            }
        }
        return Err(Error::Conflict(
            "harness change requires original auxiliary custody to settle",
        ));
    }
    Ok(overlaps)
}

/// Authoritative original Process recovery appends a terminal fact; it never replays a model.
pub(crate) fn recover_in(c: &Connection, trusted_local_direct: bool) -> Result<()> {
    let mut q = db(c.prepare(
        "SELECT json_extract(s.payload_json,'$.operation_id')
         FROM commit_log s
         WHERE s.entity_type='session' AND s.kind='auxiliary.started'
           AND NOT EXISTS(
             SELECT 1 FROM commit_log f
             WHERE f.entity_type='session'
               AND f.kind IN ('auxiliary.started','auxiliary.finished')
               AND f.kind='auxiliary.finished'
               AND f.entity_id=s.entity_id AND f.store_id=s.store_id AND f.actor=s.actor
               AND json_extract(f.payload_json,'$.operation_id')=
                   json_extract(s.payload_json,'$.operation_id'))
         ORDER BY s.seq LIMIT 10001",
    ))?;
    let pending =
        db(db(q.query_map([], |r| r.get::<_, String>(0)))?.collect::<rusqlite::Result<Vec<_>>>())?;
    drop(q);
    if pending.len() > 10000 {
        return Err(Error::Limit("unfinished auxiliary recovery bound exceeded"));
    }
    for operation in pending {
        let (fact, started) = started_in(c, &operation)?;
        let process = started.as_ref().and_then(|s| s.owner_process_id.as_deref());
        let generation = started.as_ref().and_then(|s| s.owner_store_generation);
        let dead = if let (Some(process), Some(generation)) = (process, generation) {
            let live: bool = db(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM local_process_incarnations
                 WHERE process_id=?1 AND store_generation=?2 AND state='active'
                   AND (lease_expires_at IS NULL OR lease_expires_at>?3))",
                params![process, generation, now()],
                |r| r.get(0),
            ))?;
            !live
        } else {
            if trusted_local_direct {
                return Err(Error::Conflict(
                    "direct mode found unowned auxiliary intent; reopen in owner mode for recovery",
                ));
            }
            true
        };
        if !dead {
            continue;
        }
        let error = "owning process interrupted auxiliary intent; usage may be unknown; no replay";
        let payload = if let Some(started) = started {
            serde_json::to_value(Finished {
                schema: 1,
                sync_scope: started.sync_scope,
                session_id: started.session_id,
                operation_id: operation,
                branch_id: started.branch_id,
                kind: started.kind,
                outcome: Outcome::Failed,
                output_sha256: None,
                metadata: None,
                error: Some(error.into()),
                interrupted: true,
            })
            .map_err(|_| Error::Storage("auxiliary recovery encoding"))?
        } else {
            serde_json::json!({
                "session_id": fact.session,
                "operation_id": operation,
                "kind": fact.body["kind"],
                "outcome": "failed",
                "output_sha256": null,
                "metadata": null,
                "error": error,
                "interrupted": true,
            })
        };
        durability::commit_event(
            c,
            &durability::tx_id()?,
            "auxiliary.finished",
            "session",
            &fact.session,
            Some(&fact.actor),
            payload,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
