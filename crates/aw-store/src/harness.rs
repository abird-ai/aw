//! Private immutable harness metadata; native resolution and activation are separate.
use crate::secret_store::{LocalSecretStore, SecretStore, MAX_SECRET_BYTES};
use crate::{
    agent_owner, db, host_operation, id, now, user_for_principal, workspace_writer,
    AgentPermission, SessionStore,
};
use aw_agent_core::{Error, PrincipalId, Result};
use aw_control::{
    AgentRef, HarnessDefinition, HarnessDiff, HarnessPage, HarnessPrepareReceipt, HarnessRevision,
    HarnessRevisionRef, HarnessSpec, HarnessSummary, ListHarnessesRequest,
    MAX_HARNESS_DEFINITION_BYTES,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use std::collections::BTreeMap;
use zeroize::Zeroizing;

const MAX_CANDIDATES_PER_ORIGIN: u64 = 4096;

pub(crate) struct Scope {
    pub(crate) user: String,
    pub(crate) session: String,
    pub(crate) branch: String,
    agent_ref: AgentRef,
}

pub(crate) fn authorize_origin(
    connection: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    write: bool,
) -> Result<Scope> {
    host_operation::canonical_target(origin_ref, false)?;
    let (session, branch) = agent_owner::key_for_ref(connection, origin_ref)?;
    agent_owner::authorize_permission(
        connection,
        caller,
        agent_owner::AgentKey::new(&session, &branch),
        if write {
            AgentPermission::Contribute
        } else {
            AgentPermission::View
        },
    )?;
    let user = user_for_principal(connection, caller)?
        .ok_or(Error::Denied("harness caller is unavailable"))?;
    let reference =
        AgentRef::new(origin_ref).map_err(|_| Error::Protocol("invalid harness origin"))?;
    let active: bool = db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM agent_state_current a JOIN workspaces w
           ON w.workspace_id=a.project_handle AND w.domain_id=a.domain_handle
         JOIN domain_memberships m ON m.domain_id=w.domain_id AND m.user_id=?3 AND m.status='active'
         JOIN domain_principals p ON p.domain_id=w.domain_id AND p.principal_handle=?3
           AND p.kind='user' AND p.user_id=?3 AND p.status='active'
         WHERE a.session_id=?1 AND a.branch_id=?2 AND w.archived_at IS NULL)",
        params![session, branch, user],
        |row| row.get(0),
    ))?;
    if !active {
        return Err(Error::Denied("harness Project is unavailable"));
    }
    if write {
        workspace_writer::require_workspace_writer_for_session(connection, &session)?;
    }
    Ok(Scope {
        user,
        session,
        branch,
        agent_ref: reference,
    })
}

pub(crate) fn authorize_agent(
    connection: &Connection,
    caller: &PrincipalId,
    agent: agent_owner::AgentKey<'_>,
) -> Result<Scope> {
    let reference = agent_owner::canonical_ref(connection, agent)?;
    authorize_origin(connection, caller, &reference, false)
}

pub(super) struct Candidate {
    revision: String,
    session: String,
    branch: String,
    pub(super) digest: String,
    first: String,
    second: Option<String>,
    bytes: usize,
}

impl Candidate {
    pub(super) fn revision(&self) -> &str {
        &self.revision
    }

    /// Read the authorized immutable graph outside the Store lock. A pin alone
    /// cannot prove State continuity or compatibility between writers.
    pub(super) fn declares_state(&self, store: &SessionStore) -> Result<bool> {
        Ok(read_definition(store, self)?
            .components
            .iter()
            .any(|binding| binding.component.role == aw_control::ComponentRole::State))
    }

    pub(super) fn execution_pin(
        &self,
        binding_revision: u64,
    ) -> Result<aw_agent_core::HarnessExecutionPin> {
        let pin = aw_agent_core::HarnessExecutionPin {
            revision: self.revision.clone(),
            digest: self.digest.clone(),
            binding_revision,
        };
        pin.validate()?;
        Ok(pin)
    }
}

/// The portable graph has no contract for concurrent State writers yet.
/// Check the authorized immutable payloads, not a host-supplied assertion.
pub(super) fn require_stateless_overlap(
    store: &SessionStore,
    [before, after]: [Candidate; 2],
) -> Result<()> {
    if before.declares_state(store)?
        || (before.revision != after.revision && after.declares_state(store)?)
    {
        return Err(Error::Conflict(
            "declared State requires admitted harness work to settle",
        ));
    }
    Ok(())
}

pub(super) fn candidate_in(
    connection: &Connection,
    caller: &PrincipalId,
    scope: &Scope,
    revision: &str,
) -> Result<Candidate> {
    Ok(candidate_with_authority_in(connection, caller, scope, revision)?.0)
}

pub(super) fn candidate_with_authority_in(
    connection: &Connection,
    caller: &PrincipalId,
    scope: &Scope,
    revision: &str,
) -> Result<(Candidate, crate::AgentAccessEvidence)> {
    candidate_for_owner_project_in(
        connection,
        caller,
        &scope.user,
        scope.agent_ref.project_ref(),
        revision,
    )
}

/// The destination Agent does not exist yet. Use its already authorized Project
/// and the caller's stable identity, with the same original-candidate View check.
pub(super) fn creation_candidate_in(
    connection: &Connection,
    caller: &PrincipalId,
    project: &crate::resources::project::ProjectRef,
    revision: &HarnessRevisionRef,
) -> Result<Candidate> {
    let user = user_for_principal(connection, caller)?
        .ok_or(Error::Denied("harness caller is unavailable"))?;
    Ok(candidate_for_owner_project_in(
        connection,
        caller,
        &user,
        &project.canonical(),
        revision.as_str(),
    )?
    .0)
}

fn candidate_for_owner_project_in(
    connection: &Connection,
    caller: &PrincipalId,
    user: &str,
    project: &str,
    revision: &str,
) -> Result<(Candidate, crate::AgentAccessEvidence)> {
    HarnessRevisionRef::new(revision)
        .map_err(|_| Error::Protocol("invalid harness revision reference"))?;
    let candidate = db(connection
        .query_row(
            "SELECT revision,session_id,branch_id,digest,payload_ref_1,payload_ref_2,payload_bytes
         FROM harness_candidates WHERE revision=?1 AND owner_user_id=?2 AND project_ref=?3",
            params![revision, user, project],
            |row| {
                Ok(Candidate {
                    revision: row.get(0)?,
                    session: row.get(1)?,
                    branch: row.get(2)?,
                    digest: row.get(3)?,
                    first: row.get(4)?,
                    second: row.get(5)?,
                    bytes: row.get(6)?,
                })
            },
        )
        .optional())?
    .ok_or(Error::Denied(
        "harness revision is unavailable or not permitted",
    ))?;
    let authority = agent_owner::authorize_permission(
        connection,
        caller,
        agent_owner::AgentKey::new(&candidate.session, &candidate.branch),
        AgentPermission::View,
    )?;
    let source_ref = agent_owner::canonical_ref(
        connection,
        agent_owner::AgentKey::new(&candidate.session, &candidate.branch),
    )?;
    if source_ref.rsplit_once("/a:").map(|(project, _)| project) != Some(project) {
        return Err(Error::Storage(
            "harness Project differs from its original scope",
        ));
    }
    Ok((candidate, authority))
}

fn reference_in(connection: &Connection, candidate: &Candidate) -> Result<AgentRef> {
    AgentRef::new(agent_owner::canonical_ref(
        connection,
        agent_owner::AgentKey::new(&candidate.session, &candidate.branch),
    )?)
    .map_err(|_| Error::Storage("invalid stored harness scope"))
}

pub(crate) fn receipt_for_candidate_in(
    connection: &Connection,
    caller: &PrincipalId,
    scope: &Scope,
    request_id: &str,
    revision: &str,
) -> Result<HarnessPrepareReceipt> {
    let candidate = candidate_in(connection, caller, scope, revision)?;
    let result = HarnessPrepareReceipt {
        request_id: request_id.to_owned(),
        revision: HarnessRevisionRef::new(candidate.revision.clone())
            .map_err(|_| Error::Storage("invalid stored harness revision"))?,
        scope_agent_ref: reference_in(connection, &candidate)?,
        digest: candidate.digest,
    };
    result
        .validate()
        .map_err(|_| Error::Storage("invalid harness publication receipt"))?;
    Ok(result)
}

pub(crate) fn candidate_digest_in(
    connection: &Connection,
    caller: &PrincipalId,
    scope: &Scope,
    revision: &str,
) -> Result<String> {
    Ok(candidate_in(connection, caller, scope, revision)?.digest)
}

fn read_definition(store: &SessionStore, candidate: &Candidate) -> Result<HarnessDefinition> {
    if candidate.bytes == 0
        || candidate.bytes > MAX_HARNESS_DEFINITION_BYTES
        || (candidate.bytes > MAX_SECRET_BYTES) != candidate.second.is_some()
    {
        return Err(Error::Storage("invalid harness payload bounds"));
    }
    let directory = store.directory().ok_or(Error::Denied(
        "persistent state directory required for harness metadata",
    ))?;
    let vault = LocalSecretStore::open_existing(directory)?;
    let mut bytes = Zeroizing::new(Vec::with_capacity(candidate.bytes));
    for reference in std::iter::once(&candidate.first).chain(candidate.second.as_ref()) {
        let chunk = vault.get(reference)?;
        let expected = (candidate.bytes - bytes.len()).min(MAX_SECRET_BYTES);
        if chunk.len() != expected {
            return Err(Error::Storage("harness encrypted payload length differs"));
        }
        bytes.extend_from_slice(&chunk);
    }
    let definition: HarnessDefinition = serde_json::from_slice(&bytes)
        .map_err(|_| Error::Storage("invalid stored harness definition"))?;
    let normalized = definition
        .normalize()
        .map_err(|_| Error::Storage("stored harness definition violates its contract"))?;
    let (canonical, digest) = normalized
        .canonical_json_with_digest()
        .map_err(|_| Error::Storage("cannot encode stored harness definition"))?;
    if Zeroizing::new(canonical).as_slice() != bytes.as_slice() || digest != candidate.digest {
        return Err(Error::Storage(
            "harness definition differs from its immutable digest",
        ));
    }
    Ok(normalized.into_definition())
}

fn revision_in(
    store: &SessionStore,
    connection: &Connection,
    caller: &PrincipalId,
    scope: &Scope,
    revision: &str,
) -> Result<HarnessRevision> {
    let candidate = candidate_in(connection, caller, scope, revision)?;
    let definition = read_definition(store, &candidate)?;
    Ok(HarnessRevision {
        revision: HarnessRevisionRef::new(candidate.revision.clone())
            .map_err(|_| Error::Storage("invalid stored harness revision"))?,
        scope_agent_ref: reference_in(connection, &candidate)?,
        digest: candidate.digest,
        definition,
    })
}

fn secret_ref() -> Result<String> {
    let mut entropy = [0u8; 32];
    getrandom::fill(&mut entropy)
        .map_err(|_| Error::Storage("OS randomness unavailable for harness custody"))?;
    Ok(format!(
        "sec_{}",
        entropy
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    ))
}

enum PrepareInput {
    Encoded(Zeroizing<Vec<u8>>),
    Derived(Box<aw_control::DeriveHarnessRequest>),
}

fn encode_definition(definition: HarnessDefinition) -> Result<(Zeroizing<Vec<u8>>, String)> {
    let normalized = definition
        .normalize()
        .map_err(|_| Error::Protocol("invalid harness definition"))?;
    let (bytes, digest) = normalized
        .canonical_json_with_digest()
        .map_err(|_| Error::Protocol("invalid harness definition encoding"))?;
    Ok((Zeroizing::new(bytes), digest))
}

impl SessionStore {
    /// Publish private immutable metadata. No component is resolved or executed.
    /// Exact replay precedes encrypted payload access and fresh mutation checks.
    pub fn host_harness_prepare(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        operation_key: &str,
        spec: impl Into<HarnessSpec>,
    ) -> Result<HarnessPrepareReceipt> {
        self.host_harness_prepare_with_skills(
            caller,
            origin_ref,
            operation_key,
            spec,
            &BTreeMap::new(),
        )
    }

    /// A fresh derived candidate may capture one named instruction from the owner's catalog.
    pub fn host_harness_prepare_with_skills(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        operation_key: &str,
        spec: impl Into<HarnessSpec>,
        skills: &BTreeMap<String, String>,
    ) -> Result<HarnessPrepareReceipt> {
        let (input, fingerprint) = match spec.into() {
            HarnessSpec::Definition(request) => {
                let (bytes, digest) = encode_definition(request.definition)?;
                (PrepareInput::Encoded(bytes), digest)
            }
            HarnessSpec::Derived(mut request) => {
                request
                    .changes
                    .normalize()
                    .map_err(|_| Error::Protocol("invalid harness changes"))?;
                // Fingerprint the exact edit intent before touching the base or vault.
                // Its resulting candidate still uses the normal complete-definition digest.
                let bytes = Zeroizing::new(
                    serde_json::to_vec(&request)
                        .map_err(|_| Error::Protocol("invalid harness edit encoding"))?,
                );
                let fingerprint = host_operation::hash_parts(b"aw.harness.derive.v1\0", &[&bytes]);
                (PrepareInput::Derived(request), fingerprint)
            }
        };
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let operation = host_operation::HostHarnessOperation::prepare(
            &transaction,
            caller,
            origin_ref,
            operation_key,
            fingerprint.clone(),
            matches!(input, PrepareInput::Derived(_)),
        )?;
        if let Some(receipt) = operation.replay_in(&transaction)? {
            db(transaction.commit())?;
            return Ok(receipt);
        }
        let scope = authorize_origin(&transaction, caller, origin_ref, true)?;
        let (encoded, digest) = match input {
            PrepareInput::Encoded(bytes) => (bytes, fingerprint),
            PrepareInput::Derived(request) => {
                let base = candidate_in(&transaction, caller, &scope, request.from.as_str())?;
                let definition = request
                    .changes
                    .apply_with_skills(read_definition(self, &base)?, skills)
                    .map_err(|_| Error::Protocol("changes do not apply to this harness"))?;
                encode_definition(definition)?
            }
        };
        let existing: Option<String> = db(transaction
            .query_row(
                "SELECT revision FROM harness_candidates
             WHERE owner_user_id=?1 AND session_id=?2 AND branch_id=?3 AND digest=?4",
                params![scope.user, scope.session, scope.branch, digest],
                |row| row.get(0),
            )
            .optional())?;
        if let Some(revision) = existing {
            let receipt = operation.record_in(&transaction, &revision, &digest)?;
            db(transaction.commit())?;
            return Ok(receipt);
        }
        let count: u64 = db(transaction.query_row(
            "SELECT count(*) FROM harness_candidates
             WHERE owner_user_id=?1 AND session_id=?2 AND branch_id=?3",
            params![scope.user, scope.session, scope.branch],
            |row| row.get(0),
        ))?;
        if count >= MAX_CANDIDATES_PER_ORIGIN {
            return Err(Error::Limit(
                "harness candidate capacity requires inspection",
            ));
        }
        let vault = self.local_secret_store_in(&transaction)?;
        let revision = id("hrev")?;
        let first = secret_ref()?;
        let second = (encoded.len() > MAX_SECRET_BYTES)
            .then(secret_ref)
            .transpose()?;
        let references: Vec<&str> = std::iter::once(first.as_str())
            .chain(second.as_deref())
            .collect();
        let publication = (|| {
            for (reference, chunk) in references.iter().zip(encoded.chunks(MAX_SECRET_BYTES)) {
                vault.put(reference, chunk)?;
            }
            db(transaction.execute(
                "INSERT INTO harness_candidates(
                    revision,owner_user_id,session_id,branch_id,project_ref,digest,
                    payload_ref_1,payload_ref_2,payload_bytes,created_at
                 ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                params![
                    revision,
                    scope.user,
                    scope.session,
                    scope.branch,
                    scope.agent_ref.project_ref(),
                    digest,
                    first,
                    second,
                    encoded.len(),
                    now()
                ],
            ))?;
            operation.record_in(&transaction, &revision, &digest)
        })();
        let receipt = match publication {
            Ok(receipt) => receipt,
            Err(error) => {
                // These random refs belong only to this uncommitted attempt.
                for reference in references {
                    let _ = vault.delete(reference);
                }
                return Err(error);
            }
        };
        // Do not delete custody on an uncertain commit error; operation lookup
        // must be able to inspect any accepted original publication.
        db(transaction.commit())?;
        Ok(receipt)
    }

    /// Page this creator's private metadata at one authorized origin; never open the vault.
    pub fn host_harness_list(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        request: &ListHarnessesRequest,
    ) -> Result<HarnessPage> {
        request
            .validate()
            .map_err(|_| Error::Protocol("invalid harness list request"))?;
        if self.directory().is_none() {
            return Err(Error::Unavailable(
                "harness metadata requires a persistent Store",
            ));
        }
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let mut scope = authorize_origin(&transaction, caller, origin_ref, false)?;
        if let Some(selected) = &request.scope_agent_ref {
            if selected.project_ref() != scope.agent_ref.project_ref() {
                return Err(Error::Denied("harness list scope is unavailable"));
            }
            if *selected != scope.agent_ref {
                scope = authorize_origin(&transaction, caller, selected.as_str(), false)?;
            }
        }
        let mut page = HarnessPage {
            scope_agent_ref: scope.agent_ref,
            candidates: Vec::new(),
            next_after: None,
        };
        {
            let mut query = db(transaction.prepare(
                "SELECT revision,digest FROM harness_candidates
                 WHERE owner_user_id=?1 AND session_id=?2 AND branch_id=?3 AND project_ref=?4
                   AND digest>?5 ORDER BY digest LIMIT ?6",
            ))?;
            let mut rows = db(query.query(params![
                scope.user,
                scope.session,
                scope.branch,
                page.scope_agent_ref.project_ref(),
                request.after.as_deref().unwrap_or(""),
                u32::from(request.limit) + 1,
            ]))?;
            while let Some(row) = db(rows.next())? {
                if page.candidates.len() == usize::from(request.limit) {
                    page.next_after = page.candidates.last().map(|last| last.digest.clone());
                    break;
                }
                page.candidates.push(HarnessSummary {
                    revision: HarnessRevisionRef::new(db(row.get::<_, String>(0))?)
                        .map_err(|_| Error::Storage("invalid stored harness revision"))?,
                    digest: db(row.get(1))?,
                });
            }
        }
        page.validate_for(request)
            .map_err(|_| Error::Storage("invalid stored harness page"))?;
        db(transaction.commit())?;
        Ok(page)
    }

    pub fn host_harness_get(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        revision: &str,
    ) -> Result<HarnessRevision> {
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let scope = authorize_origin(&transaction, caller, origin_ref, false)?;
        let result = revision_in(self, &transaction, caller, &scope, revision)?;
        db(transaction.commit())?;
        Ok(result)
    }

    /// Return an editable value; no persistent draft or new publication.
    pub fn host_harness_fork(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        revision: &str,
        proposed_name: Option<&str>,
    ) -> Result<HarnessDefinition> {
        let mut definition = self
            .host_harness_get(caller, origin_ref, revision)?
            .definition;
        if let Some(name) = proposed_name {
            definition.name = name.to_owned();
            definition
                .validate()
                .map_err(|_| Error::Protocol("invalid forked harness name"))?;
        }
        Ok(definition)
    }

    /// Both definitions and their disclosure checks use one original read snapshot.
    pub fn host_harness_diff(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        before: &str,
        after: &str,
    ) -> Result<HarnessDiff> {
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let scope = authorize_origin(&transaction, caller, origin_ref, false)?;
        let before = revision_in(self, &transaction, caller, &scope, before)?
            .definition
            .normalize()
            .map_err(|_| Error::Storage("invalid stored harness definition"))?;
        let after = revision_in(self, &transaction, caller, &scope, after)?
            .definition
            .normalize()
            .map_err(|_| Error::Storage("invalid stored harness definition"))?;
        let result = before.diff(&after);
        db(transaction.commit())?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_control::{
        ComponentBinding, ComponentRef, ComponentRole, HarnessField, HarnessLimits, HarnessSetting,
    };
    use aw_store_api::{SessionBackend, SessionBinding};
    use std::path::{Path, PathBuf};

    struct PrivateTemp(PathBuf);
    impl PrivateTemp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(crate::id("aw-harness-candidate").unwrap());
            aw_platform::ensure_private_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for PrivateTemp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn create_agent(store: &SessionStore, caller: &PrincipalId, root: &Path) -> String {
        let (session, branch) = store
            .create(
                caller,
                "candidate origin",
                SessionBinding {
                    working_directory: root.to_owned(),
                    tool_root: root.to_owned(),
                    system_prompt: "system".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let binding = store
            .agent_binding(caller, &session.id, &branch.id)
            .unwrap();
        format!(
            "/d:{}/i:{}/p:{}/a:{}",
            binding.domain_handle,
            binding.identity_handle,
            binding.project_handle,
            binding.agent_handle
        )
    }

    fn definition() -> HarnessDefinition {
        let refs = [
            ComponentRole::Context,
            ComponentRole::Strategy,
            ComponentRole::Route,
            ComponentRole::Toolset,
        ]
        .map(|role| ComponentRef {
            role,
            owner: "fixture.native".into(),
            id: "default".into(),
            revision: "exact-v1".into(),
            contract_version: 1,
        });
        HarnessDefinition {
            definition_schema: 1,
            tools: None,
            hooks: None,
            name: "private harness".into(),
            instructions: vec![format!("candidate-private-marker:{}", "☃".repeat(21_000))],
            context: refs[0].clone(),
            strategy: refs[1].clone(),
            route: refs[2].clone(),
            toolset: refs[3].clone(),
            limits: HarnessLimits {
                max_model_rounds: 8,
                max_tool_calls: 16,
                max_children: 0,
                max_depth: 0,
                max_output_bytes: 4096,
            },
            settings: BTreeMap::from([("padding".into(), HarnessSetting::Text("p".repeat(4096)))]),
            components: refs
                .into_iter()
                .map(|component| ComponentBinding {
                    component,
                    dependencies: vec![],
                })
                .collect(),
        }
    }

    #[test]
    fn derived_skill_captures_the_owner_body_once_per_operation() {
        let temp = PrivateTemp::new();
        let caller = PrincipalId::new("internal:fixture:skill-owner").unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let origin = create_agent(&store, &caller, &temp.0);
        let mut base = definition();
        base.instructions = vec!["base".into()];
        let base = store
            .host_harness_prepare(&caller, &origin, "base", base)
            .unwrap();
        let request = |name: &str| aw_control::DeriveHarnessRequest {
            from: base.revision.clone(),
            changes: aw_control::HarnessChanges {
                append_skill: Some(name.to_owned()),
                ..Default::default()
            },
        };
        let name = "custom-1";
        let key = "derive";
        assert!(store
            .host_harness_prepare(&caller, &origin, key, request(name))
            .is_err());
        assert_eq!(
            store.host_operation_get(&caller, &origin, key).unwrap(),
            None
        );

        let body = "  Keep the source text intact.\n";
        let mut catalog = BTreeMap::from([(name.to_owned(), body.to_owned())]);
        let first = store
            .host_harness_prepare_with_skills(&caller, &origin, key, request(name), &catalog)
            .unwrap();
        drop(store);
        let store = SessionStore::open(&temp.0).unwrap();
        assert_eq!(
            store.host_operation_get(&caller, &origin, key).unwrap(),
            Some(crate::HostOperationReceipt::HarnessPrepare(first.clone()))
        );
        assert_eq!(
            store
                .host_harness_prepare(&caller, &origin, key, request(name))
                .unwrap(),
            first
        );
        let candidate = store
            .host_harness_get(&caller, &origin, first.revision.as_str())
            .unwrap();
        assert_eq!(candidate.definition.instructions, ["base", body]);
        assert_eq!(candidate.digest, first.digest);

        catalog.insert(name.to_owned(), "New content".into());
        assert_eq!(
            store
                .host_harness_prepare_with_skills(&caller, &origin, key, request(name), &catalog)
                .unwrap(),
            first
        );
        assert!(matches!(
            store.host_harness_prepare_with_skills(
                &caller,
                &origin,
                key,
                request("another-name"),
                &catalog
            ),
            Err(Error::Conflict(_))
        ));
        let fresh = store
            .host_harness_prepare_with_skills(&caller, &origin, "fresh", request(name), &catalog)
            .unwrap();
        assert_ne!(fresh.digest, first.digest);
    }

    #[test]
    fn durable_candidates_preserve_private_custody_replay_and_current_scope() {
        let temp = PrivateTemp::new();
        let owner = PrincipalId::new("internal:fixture:harness-owner").unwrap();
        let collaborator = PrincipalId::new("internal:fixture:harness-collaborator").unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let origin = create_agent(&store, &owner, &temp.0);
        let before = store.agent_get(&owner, &origin).unwrap();

        // Reopen a populated predecessor under the normal exclusive migration path.
        {
            let connection = store.connection().unwrap();
            crate::remove_post_v62_fixture_objects(&connection);
            connection.execute_batch(
                "UPDATE store_meta SET value='62' WHERE key='schema_epoch';
                 UPDATE schema_meta SET schema_epoch=62,activation_epoch=62,migration_phase='ready' WHERE singleton=1;
                 UPDATE migration_lease SET holder_client_id=NULL,current_epoch=62,target_epoch=NULL,lease_expires_at=NULL WHERE singleton=1;
                 PRAGMA user_version=62;"
            ).unwrap();
        }
        drop(store);
        let store = SessionStore::open(&temp.0).unwrap();
        assert_eq!(store.agent_get(&owner, &origin).unwrap(), before);
        {
            let connection = store.connection().unwrap();
            assert_eq!(
                connection
                    .pragma_query_value(None, "user_version", |row| row.get::<_, u64>(0))
                    .unwrap(),
                crate::LATEST_SCHEMA_VERSION as u64
            );
            assert_eq!(
                connection
                    .query_row("SELECT count(*) FROM harness_candidates", [], |row| row
                        .get::<_, u64>(0))
                    .unwrap(),
                0
            );
        }

        let definition = definition();
        let receipt = store
            .host_harness_prepare(&owner, &origin, "prepare-1", definition.clone())
            .unwrap();
        let candidate = store
            .host_harness_get(&owner, &origin, receipt.revision.as_str())
            .unwrap();
        assert_eq!(
            candidate.definition,
            definition.clone().normalize().unwrap().into_definition()
        );
        assert_eq!(candidate.digest, receipt.digest);
        candidate.validate().unwrap();
        let mut reordered = definition.clone();
        reordered.components.reverse();
        assert_eq!(
            store
                .host_harness_prepare(&owner, &origin, "prepare-1", reordered)
                .unwrap(),
            receipt
        );
        let second = store
            .host_harness_prepare(&owner, &origin, "prepare-2", definition.clone())
            .unwrap();
        assert_eq!(second.revision, receipt.revision);
        assert_ne!(second.request_id, receipt.request_id);
        assert!(matches!(
            store.agent_send_prepare(
                &owner,
                &origin,
                &origin,
                "prepare-1",
                "must not queue",
                None
            ),
            Err(Error::Conflict(_))
        ));
        let mut changed = definition.clone();
        changed.name = "changed".into();
        assert!(matches!(
            store.host_harness_prepare(&owner, &origin, "prepare-1", changed),
            Err(Error::Conflict(_))
        ));
        {
            let connection = store.connection().unwrap();
            assert_eq!(
                connection
                    .query_row("SELECT count(*) FROM harness_candidates", [], |row| row
                        .get::<_, u64>(0))
                    .unwrap(),
                1
            );
            let (size, second): (u64, Option<String>) = connection
                .query_row(
                    "SELECT payload_bytes,payload_ref_2 FROM harness_candidates",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            assert!(size > 65536);
            assert!(second.is_some());
            assert_eq!(connection.query_row(
                "SELECT count(*) FROM audit WHERE data_json LIKE '%candidate-private-marker%'",[],
                |row|row.get::<_,u64>(0)
            ).unwrap(),0);
            assert!(connection
                .execute("UPDATE harness_candidates SET digest='invalid'", [])
                .is_err());
        }

        let fork = store
            .host_harness_fork(&owner, &origin, receipt.revision.as_str(), Some("forked"))
            .unwrap();
        let forked = store
            .host_harness_prepare(&owner, &origin, "prepare-fork", fork)
            .unwrap();
        // The compact constructor and the local full edit converge on one revision.
        let derive = aw_control::DeriveHarnessRequest {
            from: receipt.revision.clone(),
            changes: aw_control::HarnessChanges {
                name: Some("forked".into()),
                ..Default::default()
            },
        };
        let derived = store
            .host_harness_prepare(&owner, &origin, "from-base", derive.clone())
            .unwrap();
        assert_eq!(derived.revision, forked.revision);
        assert_eq!(derived.digest, forked.digest);
        assert_ne!(derived.request_id, forked.request_id);
        let mut changed_intent = derive.clone();
        changed_intent.from = forked.revision.clone();
        assert!(matches!(
            store.host_harness_prepare(&owner, &origin, "from-base", changed_intent),
            Err(Error::Conflict(_))
        ));
        let diff = store
            .host_harness_diff(
                &owner,
                &origin,
                receipt.revision.as_str(),
                forked.revision.as_str(),
            )
            .unwrap();
        assert_eq!(diff.fields, vec![HarnessField::Name]);
        assert!(diff.settings.is_empty() && diff.components.is_empty());
        drop(store);
        let store = SessionStore::open(&temp.0).unwrap();
        assert_eq!(
            store
                .host_harness_get(&owner, &origin, receipt.revision.as_str())
                .unwrap(),
            candidate
        );
        assert_eq!(store.agent_get(&owner, &origin).unwrap(), before);

        let sibling = create_agent(&store, &owner, &temp.0);
        let one = ListHarnessesRequest {
            scope_agent_ref: None,
            after: None,
            limit: 1,
        };
        let select = |agent: &str| ListHarnessesRequest {
            scope_agent_ref: Some(AgentRef::new(agent).unwrap()),
            ..one.clone()
        };
        let summary = |receipt: &HarnessPrepareReceipt| HarnessSummary {
            revision: receipt.revision.clone(),
            digest: receipt.digest.clone(),
        };
        let mut expected = [summary(&receipt), summary(&forked)];
        expected.sort_by(|a, b| a.digest.cmp(&b.digest));

        // Metadata paging and recovery of original publication need no vault reads.
        let master = temp.0.join("secrets/master.key");
        let parked = temp.0.join("secrets/master.parked");
        std::fs::rename(&master, &parked).unwrap();
        assert!(store
            .host_harness_get(&owner, &origin, receipt.revision.as_str())
            .is_err());
        assert_eq!(
            store
                .host_harness_prepare(&owner, &origin, "prepare-1", definition.clone())
                .unwrap(),
            receipt
        );
        assert_eq!(
            store
                .host_operation_get(&owner, &origin, "prepare-1")
                .unwrap(),
            Some(crate::HostOperationReceipt::HarnessPrepare(receipt.clone()))
        );
        assert_eq!(
            store
                .host_harness_prepare(&owner, &origin, "from-base", derive.clone())
                .unwrap(),
            derived
        );
        assert_eq!(
            store
                .host_operation_get(&owner, &origin, "from-base")
                .unwrap(),
            Some(crate::HostOperationReceipt::HarnessPrepare(derived))
        );
        let first = store.host_harness_list(&owner, &origin, &one).unwrap();
        assert_eq!(first.scope_agent_ref.as_str(), origin);
        assert_eq!(first.candidates, expected[..1]);
        assert_eq!(first.next_after.as_ref(), Some(&expected[0].digest));
        let continuation = ListHarnessesRequest {
            after: first.next_after.clone(),
            ..one.clone()
        };
        let last = store
            .host_harness_list(&owner, &origin, &continuation)
            .unwrap();
        assert_eq!(last.candidates, expected[1..]);
        assert_eq!(last.next_after, None);
        assert_eq!(
            store
                .host_harness_list(&owner, &sibling, &select(&origin))
                .unwrap(),
            first
        );
        let empty = store
            .host_harness_list(&owner, &origin, &select(&sibling))
            .unwrap();
        assert_eq!(empty.scope_agent_ref.as_str(), sibling);
        assert!(empty.candidates.is_empty() && empty.next_after.is_none());
        assert!(store.local_secret_store().is_err());
        let mut fresh = definition.clone();
        fresh.name = "requires-new-custody".into();
        assert!(store
            .host_harness_prepare(&owner, &origin, "missing-vault", fresh)
            .is_err());
        assert!(!master.exists());
        std::fs::rename(&parked, &master).unwrap();

        // A name set has one edit intent even when sent in another order.
        let mut selection = derive.clone();
        selection.changes.tools = Some(Some(vec!["write".into(), "read".into()]));
        let published = store
            .host_harness_prepare(&owner, &origin, "selected-tools", selection.clone())
            .unwrap();
        selection.changes.tools = Some(Some(vec!["read".into(), "write".into()]));
        assert_eq!(
            store
                .host_harness_prepare(&owner, &origin, "selected-tools", selection)
                .unwrap(),
            published
        );

        // Agent View does not disclose another user's private candidate.
        let group = store
            .create_principal_group(
                &owner,
                None,
                "candidate collaborators",
                std::slice::from_ref(&collaborator),
            )
            .unwrap();
        let revision = store.agent_get(&owner, &origin).unwrap().rev;
        store
            .agent_access_set_ref(
                &owner,
                &origin,
                &group.reference,
                Some(crate::AgentPermissions::ALL),
                revision,
            )
            .unwrap();
        {
            let connection = store.connection().unwrap();
            let user = crate::user_for_principal(&connection, &collaborator)
                .unwrap()
                .unwrap();
            let domain = origin
                .strip_prefix("/d:")
                .unwrap()
                .split('/')
                .next()
                .unwrap();
            connection.execute(
                "INSERT OR IGNORE INTO domain_memberships(domain_id,user_id,role,status,policy_revision,joined_at)
                 VALUES(?1,?2,'member','active',1,?3)",
                params![domain,user,now()]
            ).unwrap();
        }
        store.agent_get(&collaborator, &origin).unwrap();
        assert!(matches!(
            store.host_harness_prepare(&collaborator, &origin, "private-base", derive),
            Err(Error::Denied(_))
        ));
        assert!(store
            .host_harness_get(&collaborator, &origin, receipt.revision.as_str())
            .is_err());
        let empty = store
            .host_harness_list(&collaborator, &origin, &one)
            .unwrap();
        assert!(empty.candidates.is_empty() && empty.next_after.is_none());
        assert!(store
            .host_harness_list(&collaborator, &origin, &select(&sibling))
            .is_err());
        assert!(store
            .host_harness_list(&collaborator, &sibling, &select(&origin))
            .is_err());
        let other_origin = create_agent(&store, &collaborator, &temp.0);
        let own = store
            .host_harness_list(&collaborator, &other_origin, &one)
            .unwrap();
        assert_ne!(
            own.scope_agent_ref.project_ref(),
            first.scope_agent_ref.project_ref()
        );
        assert!(store
            .host_harness_list(&collaborator, &other_origin, &select(&origin))
            .is_err());
        let private = store
            .host_harness_prepare(
                &collaborator,
                &origin,
                "collaborator-prepare",
                definition.clone(),
            )
            .unwrap();
        assert_ne!(private.revision, receipt.revision);
        let private_page = store
            .host_harness_list(&collaborator, &origin, &one)
            .unwrap();
        assert_eq!(private_page.candidates, [summary(&private)]);
        assert_eq!(private_page.next_after, None);
        assert!(store
            .host_harness_get(&owner, &origin, private.revision.as_str())
            .is_err());
        // Compare the same user's candidates across two visible Agents in this Project.
        let sibling_rev = store.agent_get(&owner, &sibling).unwrap().rev;
        store
            .agent_access_set_ref(
                &owner,
                &sibling,
                &group.reference,
                Some(crate::AgentPermissions::ALL),
                sibling_rev,
            )
            .unwrap();
        let sibling_candidate = store
            .host_harness_prepare(&collaborator, &sibling, "sibling", definition.clone())
            .unwrap();
        let local = sibling_candidate.revision.as_str();
        let shared = private.revision.as_str();
        let compare =
            |before, after| store.host_harness_diff(&collaborator, &sibling, before, after);
        assert_ne!(local, shared);
        assert!(compare(local, shared).unwrap().is_empty());

        let revision = store.agent_get(&owner, &origin).unwrap().rev;
        store
            .agent_access_set_ref(&owner, &origin, &group.reference, None, revision)
            .unwrap();
        // The bound sibling remains visible. Both diff operands still need source View,
        // even an identical pair whose semantic diff would otherwise be empty.
        assert!(compare(local, local).unwrap().is_empty());
        for (before, after) in [(local, shared), (shared, local), (shared, shared)] {
            assert!(matches!(compare(before, after), Err(Error::Denied(_))));
        }
        assert!(matches!(
            store.host_harness_get(&collaborator, &sibling, shared),
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            store.host_harness_diff(&collaborator, &origin, local, local),
            Err(Error::Denied(_))
        ));
        assert!(store
            .host_harness_list(&collaborator, &origin, &one)
            .is_err());
        assert!(store
            .host_harness_get(&collaborator, &origin, private.revision.as_str())
            .is_err());
        assert!(store
            .host_harness_prepare(
                &collaborator,
                &origin,
                "collaborator-prepare",
                definition.clone()
            )
            .is_err());
        assert!(store
            .host_operation_get(&collaborator, &origin, "collaborator-prepare")
            .is_err());

        // The Agent owner shortcut cannot bypass revoked Project membership.
        {
            let connection = store.connection().unwrap();
            let user = crate::user_for_principal(&connection, &owner)
                .unwrap()
                .unwrap();
            let domain = origin
                .strip_prefix("/d:")
                .unwrap()
                .split('/')
                .next()
                .unwrap();
            connection.execute("UPDATE domain_memberships SET status='revoked' WHERE domain_id=?1 AND user_id=?2",
                params![domain,user]).unwrap();
        }
        assert!(store
            .host_harness_get(&owner, &origin, receipt.revision.as_str())
            .is_err());
        assert!(store
            .host_harness_list(&owner, &origin, &continuation)
            .is_err());
        assert!(store
            .host_harness_prepare(&owner, &origin, "prepare-1", definition)
            .is_err());
        assert!(store
            .host_operation_get(&owner, &origin, "prepare-1")
            .is_err());
    }
}
