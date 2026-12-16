//! Built-in Git SourceDriver. Blocking, trusted-host operations; never a tool
//! grant. The caller owns durable Prepared custody and the source mutation
//! barrier through publication. Dirty captures use two private-index trees;
//! the original checkout, HEAD and index are never rewritten.

mod handoff;
mod restore;
mod reviewed_derive;
mod tree;

pub use handoff::{WorktreeHandoff, WorktreeHandoffDescriptor};
pub use restore::GitRestoreLocation;
use tree::{PrivateIndexes, Snapshot};

use crate::{valid_object_id, Error as GitError, Repository};
use aw_agent_core::{
    CheckpointPolicy, DriverArtifact, DriverKey, DriverNamespace, DriverSchemaPin, DriverVersion,
    Error, ExternalEvidence, PreparedSourceOperation, RecoveryDescriptor, RecoveryField,
    RecoveryFieldKind, RecoveryInspection, Result, RetainedSourceArtifact, SchemaSupport,
    SourceAccess, SourceAnchor, SourceBinding, SourceDriverCompatibility, SourceDriverHandle,
    SourceDriverRegistry, SourceDriverSchemas, SourceIdentityField, SourceIdentityFieldKind,
    SourceName, SourceOperationKind, SourceRecoveryInput,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

const BINDING_SCHEMA: u32 = 1;
const ANCHOR_SCHEMA: u32 = 2;
const CAPTURE_RECOVERY_SCHEMA: u32 = 2;
const RESTORE_RECOVERY_SCHEMA: u32 = 3;
const DERIVE_RECOVERY_SCHEMA: u32 = 4;
const REVIEWED_DERIVE_RECOVERY_SCHEMA: u32 = 5;

fn key() -> DriverKey {
    DriverKey {
        namespace: DriverNamespace::Builtin,
        local_id: "git".into(),
    }
}

fn schema(current: u32) -> SchemaSupport {
    SchemaSupport {
        compatible_from: 1,
        current,
    }
}

fn schemas() -> SourceDriverSchemas {
    SourceDriverSchemas {
        binding: schema(BINDING_SCHEMA),
        anchor: schema(ANCHOR_SCHEMA),
        recovery: schema(REVIEWED_DERIVE_RECOVERY_SCHEMA),
    }
}

fn git_error(error: GitError) -> Error {
    match error {
        GitError::Limit(reason) => Error::Limit(reason),
        GitError::Unsupported(reason) => Error::Denied(reason),
        GitError::Stale => Error::Conflict("Git source changed"),
        GitError::Timeout | GitError::MutationUnknown => {
            Error::Conflict("Git source effect uncertain; inspect the Prepared operation")
        }
        _ => Error::Storage("Git source unavailable or invalid"),
    }
}

fn is_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_oid(value: &str) -> bool {
    valid_object_id(value) && !value.bytes().any(|b| b.is_ascii_uppercase())
}

fn validate_source_ref(value: &str) -> Result<()> {
    if !value.strip_prefix("git:").is_some_and(is_digest) {
        return Err(Error::Denied("invalid Git source identity"));
    }
    Ok(())
}

fn validate_checkpoint_id(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 128
        || !value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
    {
        return Err(Error::Config("invalid Git checkpoint identity".into()));
    }
    Ok(())
}

fn retention_ref(checkpoint_id: &str, name: &SourceName) -> String {
    format!("refs/aw/checkpoints/{checkpoint_id}/{}", name.as_str())
}

fn materialization_parts(binding: &SourceBinding) -> Result<(&str, &Path)> {
    binding.validate()?;
    if binding.driver != key() || binding.binding_schema != BINDING_SCHEMA {
        return Err(Error::Denied("incompatible Git SourceBinding"));
    }
    validate_source_ref(&binding.source_ref)?;
    let (stamp, path) = binding
        .materialization
        .split_once(':')
        .ok_or(Error::Denied("invalid Git materialization identity"))?;
    if !is_digest(stamp) || !Path::new(path).is_absolute() {
        return Err(Error::Denied("invalid Git materialization identity"));
    }
    Ok((stamp, Path::new(path)))
}

fn hash_part(hash: &mut Sha256, bytes: &[u8]) {
    hash.update((bytes.len() as u64).to_be_bytes());
    hash.update(bytes);
}

fn prepare_operation(
    operation: SourceOperationKind,
    version: u32,
    domain: &[u8],
    prepare_id: &str,
    fields: Vec<RecoveryField>,
) -> Result<PreparedSourceOperation> {
    let mut hash = Sha256::new();
    hash.update(domain);
    hash_part(&mut hash, prepare_id.as_bytes());
    for field in &fields {
        hash_part(&mut hash, field.name.as_bytes());
        hash_part(&mut hash, field.value.as_bytes());
    }
    PreparedSourceOperation::new(
        operation,
        RecoveryDescriptor::new(
            key(),
            version,
            prepare_id,
            format!("{:x}", hash.finalize()),
            fields,
        )?,
    )
}

fn descriptor_field<'a>(descriptor: &'a RecoveryDescriptor, name: &str) -> Result<&'a str> {
    descriptor
        .fields
        .iter()
        .find(|field| field.name == name)
        .map(|field| field.value.as_str())
        .ok_or(Error::Storage("missing Git recovery descriptor field"))
}

fn access_name(access: SourceAccess) -> &'static str {
    match access {
        SourceAccess::ReadOnly => "ro",
        SourceAccess::ReadWrite => "rw",
    }
}

fn policy_name(policy: CheckpointPolicy) -> &'static str {
    match policy {
        CheckpointPolicy::Required => "required",
        CheckpointPolicy::Ephemeral => "ephemeral",
    }
}

fn parse_access(value: &str) -> Result<SourceAccess> {
    match value {
        "ro" => Ok(SourceAccess::ReadOnly),
        "rw" => Ok(SourceAccess::ReadWrite),
        _ => Err(Error::Storage("invalid Git recovery access")),
    }
}

fn parse_policy(value: &str) -> Result<CheckpointPolicy> {
    match value {
        "required" => Ok(CheckpointPolicy::Required),
        "ephemeral" => Ok(CheckpointPolicy::Ephemeral),
        _ => Err(Error::Storage("invalid Git recovery policy")),
    }
}

// Local directory identities are observations, not authority or live leases.
// A replaced repository/checkout cannot be adopted merely by reusing its path.
fn repository_stamps(repo: &Repository) -> Result<(String, String)> {
    repo.validate_binding().map_err(git_error)?;
    let identity = repo
        .identity
        .as_ref()
        .ok_or(Error::Storage("Git directory identity unavailable"))?;
    // A ref in a borrowing repository does not protect objects from GC in
    // its alternate object database. Require locally owned object storage.
    let objects = repo.common.join("objects");
    let objects_id = aw_platform::DirectoryIdentity::open(&objects)?;
    for path in ["info/alternates", "info/http-alternates"] {
        match std::fs::symlink_metadata(objects.join(path)) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
            Ok(_) => {
                return Err(Error::Denied(
                    "Git source refuses alternate object databases",
                ))
            }
        }
    }
    let mut source = Sha256::new();
    source.update(b"aw-git-source-v1\0");
    hash_directory(&mut source, &repo.common, &identity.common)?;
    hash_directory(&mut source, &objects, &objects_id)?;
    let source = format!("git:{:x}", source.finalize());

    let mut checkout = Sha256::new();
    checkout.update(b"aw-git-checkout-v1\0");
    hash_part(&mut checkout, source.as_bytes());
    for (path, dir) in [
        (&repo.root, &identity.root),
        (&repo.git_dir, &identity.git_dir),
    ] {
        hash_directory(&mut checkout, path, dir)?;
    }
    Ok((source, format!("{:x}", checkout.finalize())))
}

fn hash_directory(
    hash: &mut Sha256,
    path: &Path,
    identity: &aw_platform::DirectoryIdentity,
) -> Result<()> {
    let (volume, object) = identity.identity()?;
    hash.update(volume.to_be_bytes());
    hash.update(object.to_be_bytes());
    hash_part(
        hash,
        path.to_str()
            .ok_or(Error::Denied("Git source requires UTF-8 paths"))?
            .as_bytes(),
    );
    Ok(())
}

/// Immutable Git content identity plus the AW-owned retention reference.
/// The reference is object custody, not a source/disclosure grant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitSourceAnchor {
    pub driver: DriverKey,
    pub anchor_schema: u32,
    pub source_ref: String,
    pub name: SourceName,
    pub access: SourceAccess,
    pub checkpoint_policy: CheckpointPolicy,
    pub checkpoint_id: String,
    pub base_commit: String,
    pub captured_commit: String,
}

impl GitSourceAnchor {
    pub fn pin(&self) -> Result<DriverSchemaPin> {
        DriverSchemaPin::new(
            self.driver.clone(),
            DriverArtifact::Anchor,
            self.anchor_schema,
        )
    }

    pub fn validate(&self) -> Result<()> {
        self.name.validate()?;
        validate_source_ref(&self.source_ref)?;
        validate_checkpoint_id(&self.checkpoint_id)?;
        if self.driver != key() || !schema(ANCHOR_SCHEMA).supports(self.anchor_schema) {
            return Err(Error::Denied("incompatible Git SourceAnchor"));
        }
        if !is_oid(&self.base_commit)
            || !is_oid(&self.captured_commit)
            || self.captured_commit.len() != self.base_commit.len()
            || (self.anchor_schema == 1 && self.captured_commit != self.base_commit)
        {
            return Err(Error::Denied("unsupported Git anchor identity"));
        }
        Ok(())
    }

    pub fn retention_ref(&self) -> String {
        retention_ref(&self.checkpoint_id, &self.name)
    }

    pub fn is_dirty(&self) -> bool {
        self.captured_commit != self.base_commit
    }
}

impl TryFrom<&GitSourceAnchor> for SourceAnchor {
    type Error = Error;

    fn try_from(anchor: &GitSourceAnchor) -> Result<Self> {
        anchor.validate()?;
        let result = Self {
            name: anchor.name.clone(),
            driver: anchor.driver.clone(),
            anchor_schema: anchor.anchor_schema,
            source_ref: anchor.source_ref.clone(),
            access: anchor.access,
            checkpoint_policy: anchor.checkpoint_policy,
            identity: anchor.captured_commit.clone(),
            retention: anchor.retention_ref(),
            fields: vec![SourceIdentityField::new(
                "base",
                SourceIdentityFieldKind::Version,
                &anchor.base_commit,
            )?],
        };
        result.validate()?;
        Ok(result)
    }
}

impl TryFrom<&SourceAnchor> for GitSourceAnchor {
    type Error = Error;

    fn try_from(anchor: &SourceAnchor) -> Result<Self> {
        anchor.validate()?;
        let [base] = anchor.fields.as_slice() else {
            return Err(Error::Denied("invalid Git anchor fields"));
        };
        if base.name != "base" || base.kind != SourceIdentityFieldKind::Version {
            return Err(Error::Denied("invalid Git anchor base identity"));
        }
        let checkpoint_id = anchor
            .retention
            .strip_prefix("refs/aw/checkpoints/")
            .and_then(|reference| reference.split_once('/'))
            .filter(|(_, name)| *name == anchor.name.as_str())
            .map(|(checkpoint, _)| checkpoint)
            .ok_or(Error::Denied("invalid Git anchor retention identity"))?;
        let result = Self {
            name: anchor.name.clone(),
            driver: anchor.driver.clone(),
            anchor_schema: anchor.anchor_schema,
            source_ref: anchor.source_ref.clone(),
            access: anchor.access,
            checkpoint_policy: anchor.checkpoint_policy,
            checkpoint_id: checkpoint_id.into(),
            base_commit: base.value.clone(),
            captured_commit: anchor.identity.clone(),
        };
        result.validate()?;
        Ok(result)
    }
}

struct CaptureObservation {
    tree: String,
    status: String,
}

struct CapturePlan {
    binding: SourceBinding,
    checkpoint_id: String,
    base: String,
    // Schema 1 was clean HEAD only; its descriptor encoding remains exact.
    observation: Option<CaptureObservation>,
}

impl CapturePlan {
    fn fields(&self) -> Result<Vec<RecoveryField>> {
        use RecoveryFieldKind::{Digest, Id, Reference, Version};
        let binding = &self.binding;
        let access = access_name(binding.access);
        let policy = policy_name(binding.checkpoint_policy);
        let mut fields = [
            ("checkpoint", Id, self.checkpoint_id.as_str()),
            ("name", Id, binding.name.as_str()),
            ("source", Reference, binding.source_ref.as_str()),
            (
                "materialization",
                Reference,
                binding.materialization.as_str(),
            ),
            ("base", Version, self.base.as_str()),
            ("access", Id, access),
            ("checkpoint_policy", Id, policy),
        ]
        .into_iter()
        .map(|(name, kind, value)| RecoveryField::new(name, kind, value))
        .collect::<Result<Vec<_>>>()?;
        if let Some(observation) = &self.observation {
            fields.push(RecoveryField::new("tree", Digest, &observation.tree)?);
            fields.push(RecoveryField::new("status", Digest, &observation.status)?);
        }
        Ok(fields)
    }

    fn prepare(&self, prepare_id: &str) -> Result<PreparedSourceOperation> {
        let (version, domain): (u32, &[u8]) = if self.observation.is_some() {
            (CAPTURE_RECOVERY_SCHEMA, b"aw-git-capture-v2\0")
        } else {
            (1, b"aw-git-capture-v1\0")
        };
        prepare_operation(
            SourceOperationKind::Capture,
            version,
            domain,
            prepare_id,
            self.fields()?,
        )
    }

    fn decode(prepared: &PreparedSourceOperation) -> Result<Self> {
        prepared.validate()?;
        let descriptor = &prepared.descriptor;
        if prepared.operation != SourceOperationKind::Capture
            || descriptor.driver != key()
            || !schema(CAPTURE_RECOVERY_SCHEMA).supports(descriptor.recovery_schema)
        {
            return Err(Error::Denied("incompatible Git capture descriptor"));
        }
        let field = |name| descriptor_field(descriptor, name);
        let binding = SourceBinding {
            name: SourceName::new(field("name")?)?,
            driver: key(),
            binding_schema: BINDING_SCHEMA,
            source_ref: field("source")?.into(),
            materialization: field("materialization")?.into(),
            access: parse_access(field("access")?)?,
            checkpoint_policy: parse_policy(field("checkpoint_policy")?)?,
        };
        materialization_parts(&binding)?;
        let checkpoint_id = field("checkpoint")?.to_owned();
        validate_checkpoint_id(&checkpoint_id)?;
        let base = field("base")?.to_owned();
        if !is_oid(&base) {
            return Err(Error::Storage("invalid Git capture commit"));
        }
        let observation = if descriptor.recovery_schema == 1 {
            None
        } else {
            let tree = field("tree")?;
            let status = field("status")?;
            if !is_digest(tree) || !is_digest(status) {
                return Err(Error::Storage("invalid Git capture observation"));
            }
            Some(CaptureObservation {
                tree: tree.into(),
                status: status.into(),
            })
        };
        let plan = Self {
            binding,
            checkpoint_id,
            base,
            observation,
        };
        // One canonical descriptor encoding; reject extra/changed fields,
        // kinds and prepared identity instead of interpreting another schema.
        if plan.prepare(&descriptor.prepare_id)? != *prepared {
            return Err(Error::Storage(
                "Git capture descriptor does not match its identity",
            ));
        }
        Ok(plan)
    }

    fn check_observation(&self, snapshot: &Snapshot) -> Result<()> {
        let expected = self
            .observation
            .as_ref()
            .ok_or(Error::Storage("Git tree observation unavailable"))?;
        if snapshot.base != self.base
            || snapshot.tree.fingerprint() != expected.tree
            || snapshot.status != expected.status
        {
            return Err(Error::Conflict(
                "Git source changed after capture preparation",
            ));
        }
        Ok(())
    }

    fn anchor(&self, captured_commit: String) -> GitSourceAnchor {
        GitSourceAnchor {
            driver: key(),
            anchor_schema: if self.observation.is_some() {
                ANCHOR_SCHEMA
            } else {
                1
            },
            source_ref: self.binding.source_ref.clone(),
            name: self.binding.name.clone(),
            access: self.binding.access,
            checkpoint_policy: self.binding.checkpoint_policy,
            checkpoint_id: self.checkpoint_id.clone(),
            base_commit: self.base.clone(),
            captured_commit,
        }
    }
}

// Disable replacement objects for exact content identity. Existing Repository
// runner owns all other subprocess containment, bounded IO and config policy.
fn run(repo: &Repository, args: &[&str]) -> Result<Vec<u8>> {
    run_os(
        repo,
        &args.iter().map(OsString::from).collect::<Vec<_>>(),
        None,
        None,
    )
}

fn run_os(
    repo: &Repository,
    args: &[OsString],
    input: Option<&[u8]>,
    index: Option<&Path>,
) -> Result<Vec<u8>> {
    repo.validate_directories().map_err(git_error)?;
    let mut command = vec![OsString::from("--no-replace-objects")];
    if index.is_some() {
        // A private index must not create sharedindex or sparse-index state
        // next to the real index, or inherit sparse checkout semantics.
        command.extend(
            [
                "-c",
                "core.splitIndex=false",
                "-c",
                "core.sparseCheckout=false",
                "-c",
                "index.sparse=false",
            ]
            .map(OsString::from),
        );
    }
    command.extend_from_slice(args);
    crate::process::run(
        &repo.git,
        &repo.root,
        &command,
        input,
        repo.timeout,
        false,
        index,
    )
    .map_err(git_error)
}

fn head(repo: &Repository) -> Result<String> {
    let output = run(repo, &["rev-parse", "--verify", "HEAD^{commit}"])?;
    tree::object_id(&output)
}

// Schema-1 capture recovery retains its original clean-only admission rules.
fn legacy_clean_head(repo: &Repository) -> Result<String> {
    repo.guard_managed_checkout().map_err(git_error)?;
    let base = head(repo)?;
    // Schema 1 never admitted gitlinks. Keep its recovery semantics distinct
    // from schema 2 rather than widening an already-prepared observation.
    let tree = run(repo, &["ls-tree", "-r", "-z", &base])?;
    if tree
        .split(|b| *b == 0)
        .any(|entry| entry.starts_with(b"160000 "))
    {
        return Err(Error::Denied("Git submodule capture is not yet supported"));
    }
    let index = run(repo, &["ls-files", "-v", "--stage", "-z"])?;
    for entry in index.split(|b| *b == 0).filter(|entry| !entry.is_empty()) {
        let metadata = entry.split(|b| *b == b'\t').next().unwrap_or_default();
        if !metadata.starts_with(b"H ")
            || metadata.starts_with(b"H 160000 ")
            || !metadata.ends_with(b" 0")
        {
            return Err(Error::Denied(
                "Git capture refuses gitlinks, conflicts or hidden index entries",
            ));
        }
    }
    if !run(
        repo,
        &[
            "status",
            "--porcelain=v2",
            "-z",
            "--untracked-files=all",
            "--ignore-submodules=all",
        ],
    )?
    .is_empty()
    {
        return Err(Error::Conflict("dirty Git capture is not yet supported"));
    }
    if head(repo)? != base {
        return Err(Error::Conflict(
            "Git HEAD changed during capture preparation",
        ));
    }
    repo.validate_binding().map_err(git_error)?;
    Ok(base)
}

// Exact private reference lookup; refuse symbolic refs and ambiguous descendants.
fn retained_commit(repo: &Repository, reference: &str) -> Result<Option<String>> {
    let output = run(
        repo,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname) %(symref)",
            reference,
        ],
    )?;
    if output.is_empty() {
        return Ok(None);
    }
    let line = std::str::from_utf8(&output)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(Error::Storage("invalid Git retention reference"))?;
    let mut parts = line.split(' ');
    let actual = parts.next();
    let object = parts.next().filter(|s| is_oid(s));
    if actual != Some(reference) || parts.next() != Some("") || parts.next().is_some() {
        return Err(Error::Conflict(
            "Git retention reference changed or is ambiguous",
        ));
    }
    Ok(Some(
        object
            .ok_or(Error::Storage("invalid Git retained object"))?
            .to_owned(),
    ))
}

/// Distinguish absent retention from an unreadable or broken ref.
fn retained_for_release(repo: &Repository, reference: &str) -> Result<Option<String>> {
    match repo.run(&["show-ref", "--exists", reference], None, false) {
        Err(GitError::Exit(2)) => {
            if retained_commit(repo, reference)?.is_some() {
                return Err(Error::Conflict("Git retention lookup is inconsistent"));
            }
            Ok(None)
        }
        Ok(_) => retained_commit(repo, reference)?
            .map(Some)
            .ok_or(Error::Conflict("Git retention is present but unreadable")),
        Err(error) => Err(git_error(error)),
    }
}

fn release_exact_retention(repo: &Repository, anchor: &GitSourceAnchor) -> Result<()> {
    let reference = anchor.retention_ref();
    match retained_for_release(repo, &reference)? {
        None => return Ok(()),
        Some(current) if current == anchor.captured_commit => {}
        Some(_) => return Err(Error::Conflict("retired Git retention reference changed")),
    }
    repo.validate_binding().map_err(git_error)?;
    run(
        repo,
        &[
            "-c",
            "core.logAllRefUpdates=false",
            "update-ref",
            "--no-deref",
            "-d",
            &reference,
            &anchor.captured_commit,
        ],
    )
    .map_err(|_| Error::Conflict("Git retention release uncertain; inspect original anchor"))?;
    if repository_stamps(repo)?.0 != anchor.source_ref
        || retained_for_release(repo, &reference)?.is_some()
    {
        return Err(Error::Conflict(
            "Git retention release could not be verified",
        ));
    }
    Ok(())
}

enum RetainedAnchor {
    Verified(Option<String>),
    Damaged,
}

fn inspect_retained(repo: &Repository, anchor: &GitSourceAnchor) -> Result<RetainedAnchor> {
    anchor.validate()?;
    repo.guard_local_content().map_err(git_error)?;
    if repository_stamps(repo)?.0 != anchor.source_ref {
        return Err(Error::Conflict("Git anchor belongs to another repository"));
    }
    let reference = anchor.retention_ref();
    let Some(oid) = retained_commit(repo, &reference)? else {
        // for-each-ref can omit a broken ref. Confirm absence with the
        // same exact check as retirement, without releasing anything.
        if retained_for_release(repo, &reference)?.is_some() {
            return Err(Error::Conflict("Git retention lookup is inconsistent"));
        }
        return Ok(RetainedAnchor::Damaged);
    };
    if oid != anchor.captured_commit
        || !retained_tree_present(repo, &anchor.captured_commit)?
        || (anchor.is_dirty() && !retained_tree_present(repo, &anchor.base_commit)?)
    {
        return Ok(RetainedAnchor::Damaged);
    }
    let synthetic = anchor
        .is_dirty()
        .then(|| synthetic_identity(repo, anchor))
        .transpose()?;
    Ok(RetainedAnchor::Verified(synthetic))
}

fn verify_retained(repo: &Repository, anchor: &GitSourceAnchor) -> Result<Option<String>> {
    match inspect_retained(repo, anchor)? {
        RetainedAnchor::Verified(synthetic) => Ok(synthetic),
        RetainedAnchor::Damaged => Err(Error::Conflict(
            "Git anchor retention is unavailable or changed",
        )),
    }
}

// Keep healthy checks quiet. On a failed object lookup/traversal only,
// require an explicit missing OID before reporting damage. A timeout,
// denied repository or inconclusive bounded diagnostic remains an error.
fn retained_tree_present(repo: &Repository, commit: &str) -> Result<bool> {
    let failure = match verify_commit_tree(repo, commit) {
        Ok(()) => return Ok(true),
        Err(error @ Error::Storage(_)) => error,
        Err(error) => return Err(error),
    };
    let kind = run_os(
        repo,
        &["cat-file", "--batch-check=%(objecttype)"].map(OsString::from),
        Some(format!("{commit}\n").as_bytes()),
        None,
    )?;
    if kind == format!("{commit} missing\n").as_bytes() {
        return Ok(false);
    }
    if kind == b"commit\n" {
        let objects = run(
            repo,
            &[
                "rev-list",
                "--no-walk",
                "--objects",
                "--no-object-names",
                "--missing=print",
                commit,
            ],
        )?;
        if objects.split(|&b| b == b'\n').any(|line| {
            line.strip_prefix(b"?")
                .and_then(|oid| std::str::from_utf8(oid).ok())
                .is_some_and(is_oid)
        }) {
            return Ok(false);
        }
    }
    Err(failure)
}

fn synthetic_payload(tree: &str, base: &str, identity: &str) -> String {
    format!("tree {tree}\nparent {base}\nauthor AW Checkpoint <checkpoint@aw.invalid> 0 +0000\ncommitter AW Checkpoint <checkpoint@aw.invalid> 0 +0000\n\nAW capture {identity}\n")
}

fn write_synthetic(repo: &Repository, tree: &str, base: &str, identity: &str) -> Result<String> {
    let payload = synthetic_payload(tree, base, identity);
    let args = ["hash-object", "-t", "commit", "-w", "--stdin"].map(OsString::from);
    tree::object_id(&run_os(repo, &args, Some(payload.as_bytes()), None)?)
}

fn tree_oid(repo: &Repository, commit: &str) -> Result<String> {
    tree::object_id(&run(
        repo,
        &["rev-parse", "--verify", &format!("{commit}^{{tree}}")],
    )?)
}

fn synthetic_identity(repo: &Repository, anchor: &GitSourceAnchor) -> Result<String> {
    let payload = run(repo, &["cat-file", "commit", &anchor.captured_commit])?;
    let stamp = std::str::from_utf8(&payload)
        .ok()
        .and_then(|text| text.strip_suffix('\n'))
        .and_then(|text| text.rsplit_once("\nAW capture "))
        .map(|(_, stamp)| stamp)
        .filter(|stamp| is_digest(stamp))
        .ok_or(Error::Storage("invalid Git synthetic commit identity"))?;
    let tree = tree_oid(repo, &anchor.captured_commit)?;
    if tree == tree_oid(repo, &anchor.base_commit)?
        || payload != synthetic_payload(&tree, &anchor.base_commit, stamp).as_bytes()
    {
        return Err(Error::Conflict(
            "Git synthetic commit differs from capture contract",
        ));
    }
    Ok(stamp.to_owned())
}

fn verify_prepared_anchor(
    repo: &Repository,
    plan: &CapturePlan,
    prepared: &PreparedSourceOperation,
    anchor: &GitSourceAnchor,
) -> Result<()> {
    if plan.anchor(anchor.captured_commit.clone()) != *anchor {
        return Err(Error::Conflict("Git anchor differs from prepared capture"));
    }
    let synthetic = verify_retained(repo, anchor)?;
    if let Some(observation) = &plan.observation {
        if tree::committed_tree(repo, &anchor.captured_commit)?.fingerprint() != observation.tree
            || synthetic
                .as_deref()
                .is_some_and(|stamp| stamp != prepared.descriptor.prepared_identity)
        {
            return Err(Error::Conflict(
                "Git retained tree differs from prepared capture",
            ));
        }
    }
    Ok(())
}

fn verify_commit_tree(repo: &Repository, commit: &str) -> Result<()> {
    if run(repo, &["cat-file", "-t", commit])? != b"commit\n" {
        return Err(Error::Storage("Git retained object is not a commit"));
    }
    // Check this exact snapshot's reachable tree/blob objects, not all history.
    // Quiet traversal avoids transferring the object list into our wire buffer.
    run(
        repo,
        &[
            "rev-list",
            "--no-walk",
            "--objects",
            "--quiet",
            "--missing=error",
            commit,
        ],
    )?;
    Ok(())
}

/// Verify an operator-provisioned, standalone detached checkout against an
/// exact commit. This is a read-only bootstrap check, not a source grant or
/// a reservation against external writers. Reuse the restore verifier so
/// ignored files, missing objects, hidden index entries and foreign
/// filesystem leaves cannot masquerade as a clean initial tree.
pub fn verify_pinned_checkout(repo: &Repository, commit: &str) -> Result<()> {
    if !is_oid(commit)
        || repo.git_dir() != repo.root().join(".git")
        || repo.common_dir() != repo.git_dir()
    {
        return Err(Error::Denied(
            "expected a standalone Git checkout and exact base commit",
        ));
    }
    let stamps = repository_stamps(repo)?;
    let require_base = || {
        if !run(
            repo,
            &["for-each-ref", "--format=%(refname)", "refs/replace"],
        )?
        .is_empty()
        {
            return Err(Error::Denied(
                "pinned Git checkout refuses replacement objects",
            ));
        }
        if head(repo)? != commit
            || !repo
                .run(&["symbolic-ref", "--quiet", "HEAD"], None, true)
                .map_err(git_error)?
                .is_empty()
        {
            return Err(Error::Conflict(
                "checkout is not detached at the approved base",
            ));
        }
        Ok(())
    };
    require_base()?;
    repo.guard_managed_checkout().map_err(git_error)?;
    verify_commit_tree(repo, commit)?;
    tree::verify_committed_checkout(repo, commit)?;
    require_base()?;
    if repository_stamps(repo)? != stamps {
        return Err(Error::Conflict("pinned Git repository identity changed"));
    }
    Ok(())
}

fn binding_for_repo(
    repo: &Repository,
    name: SourceName,
    access: SourceAccess,
    checkpoint_policy: CheckpointPolicy,
) -> Result<SourceBinding> {
    repo.guard_managed_checkout().map_err(git_error)?;
    let (source_ref, stamp) = repository_stamps(repo)?;
    let path = repo
        .root()
        .to_str()
        .ok_or(Error::Denied("Git binding requires a UTF-8 path"))?;
    let binding = SourceBinding {
        name,
        driver: key(),
        binding_schema: BINDING_SCHEMA,
        source_ref,
        materialization: format!("{stamp}:{path}"),
        access,
        checkpoint_policy,
    };
    binding.validate()?;
    Ok(binding)
}

/// Exact independently authorized checkout location. A physical identity
/// observes a directory, but grants no access to it or its Git backing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitSourceLocation {
    pub name: SourceName,
    pub repository: PathBuf,
    pub repository_identity: (u64, u64),
}

/// Independently approved, existing empty private layout. This is an
/// observed physical identity, not permission to disclose or use it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitSourceFreeLayout {
    pub root: PathBuf,
    pub identity: (u64, u64),
}

fn pin_checkout(root: &Path, identity: (u64, u64)) -> Result<aw_platform::DirectoryIdentity> {
    if !root.is_absolute() || root.canonicalize()? != root {
        return Err(Error::Denied(
            "Git approval requires a canonical checkout root",
        ));
    }
    let pin = aw_platform::DirectoryIdentity::open(root)?;
    if pin.identity()? != identity || !pin.is_current(root)? {
        return Err(Error::Conflict("approved Git checkout directory changed"));
    }
    // Never discover a repository by ascending outside the approved root.
    let dotgit = root.join(".git");
    let metadata = fs::symlink_metadata(&dotgit)?;
    if !(metadata.is_file() || metadata.is_dir()) || aw_platform::path_is_link_like(&dotgit)? {
        return Err(Error::Denied(
            "Git approval requires an exact checkout root",
        ));
    }
    Ok(pin)
}

/// Concrete built-in registration. The host chooses an absolute trusted Git
/// executable and authorized repositories; registry publication grants nothing.
pub struct GitSourceDriver {
    git: PathBuf,
}

impl aw_agent_core::SourceDriverUpgrade<Self> for GitSourceDriver {
    fn validate_replacement(
        &self,
        previous: &Self,
        driver: &DriverKey,
        declared: SourceDriverSchemas,
    ) -> Result<()> {
        // Both definitions are this exact compiled native implementation.
        // Git executable selection is its only configuration. A different
        // executable is not evidence of equivalent recovery semantics.
        if driver != &key() || declared != schemas() || self.git != previous.git {
            return Err(Error::Conflict(
                "Git SourceDriver replacement configuration differs",
            ));
        }
        Ok(())
    }
}

impl SourceDriverCompatibility for GitSourceDriver {
    fn validate_retained(&self, artifact: RetainedSourceArtifact<'_>) -> Result<()> {
        match artifact {
            RetainedSourceArtifact::Binding(binding) => {
                materialization_parts(binding)?;
            }
            RetainedSourceArtifact::Anchor { checkpoint, anchor } => {
                let decoded = GitSourceAnchor::try_from(anchor)?;
                if decoded.checkpoint_id != checkpoint
                    || SourceAnchor::try_from(&decoded)? != *anchor
                {
                    return Err(Error::Conflict(
                        "Git retained anchor differs from checkpoint identity",
                    ));
                }
            }
            RetainedSourceArtifact::Materialization { binding, source } => {
                if source.name != binding.name {
                    return Err(Error::Conflict("Git retained materialization name differs"));
                }
                restore::validate_retained_materialization(&source.prepared, binding)?;
            }
            RetainedSourceArtifact::Recovery { source, input } => {
                let input = input.ok_or(Error::Conflict(
                    "Git recovery replacement requires original typed input",
                ))?;
                match input {
                    SourceRecoveryInput::Binding(binding) if source.name == binding.name => {
                        if source.prepared.operation == SourceOperationKind::Capture {
                            let plan = CapturePlan::decode(&source.prepared)?;
                            if plan.binding != *binding
                                || plan.checkpoint_id != source.prepared.descriptor.prepare_id
                            {
                                return Err(Error::Conflict(
                                    "Git capture descriptor differs from original input",
                                ));
                            }
                        } else {
                            restore::validate_derive_input(&source.prepared, binding)?;
                        }
                    }
                    SourceRecoveryInput::Anchor(anchor) if source.name == anchor.name => {
                        restore::validate_restore_input(&source.prepared, anchor)?;
                    }
                    _ => return Err(Error::Conflict("Git recovery input name differs")),
                }
            }
        }
        Ok(())
    }
}

impl GitSourceDriver {
    pub fn new(git: impl AsRef<Path>) -> Result<Self> {
        let git = git.as_ref();
        if !git.is_absolute() {
            return Err(Error::Config(
                "absolute trusted Git executable required".into(),
            ));
        }
        let git = git.canonicalize()?;
        if !git.is_file() {
            return Err(Error::Config("trusted Git executable unavailable".into()));
        }
        Ok(Self { git })
    }

    pub fn register(self, registry: &SourceDriverRegistry) -> Result<SourceDriverHandle<Self>> {
        let version = DriverVersion::new("git-source-v1", 1)?;
        registry.register((key(), version), schemas(), self)
    }

    fn repository(&self, path: &Path) -> Result<Repository> {
        Repository::discover(&self.git, path).map_err(git_error)
    }

    pub fn binding(
        &self,
        path: &Path,
        name: SourceName,
        access: SourceAccess,
        checkpoint_policy: CheckpointPolicy,
    ) -> Result<SourceBinding> {
        binding_for_repo(&self.repository(path)?, name, access, checkpoint_policy)
    }

    fn binding_repository(&self, binding: &SourceBinding) -> Result<Repository> {
        let (stamp, path) = materialization_parts(binding)?;
        let repo = self.repository(path)?;
        let (source, current_stamp) = repository_stamps(&repo)?;
        if repo.root() != path || source != binding.source_ref || current_stamp != stamp {
            return Err(Error::Conflict(
                "Git source or materialization identity changed",
            ));
        }
        Ok(repo)
    }

    /// Verify a durable binding against an independently host-approved root.
    /// Never discover a repository at a path selected by binding metadata
    /// alone. The returned Repository retains the verified directory pins;
    /// it does not confer filesystem or source authority.
    pub fn verify_materialization(
        &self,
        binding: &SourceBinding,
        approved_root: &Path,
        approved_identity: (u64, u64),
    ) -> Result<Repository> {
        let (_, path) = materialization_parts(binding)?;
        if path != approved_root {
            return Err(Error::Denied(
                "Git materialization differs from the approved directory",
            ));
        }
        // Refuse a substituted directory before even querying Git there.
        // Keep the original pin until the verified repository pins exist.
        let approved = pin_checkout(approved_root, approved_identity)?;
        let repo = self.binding_repository(binding)?;
        if repo.root_identity().map_err(git_error)? != approved_identity
            || !approved.is_current(approved_root)?
        {
            return Err(Error::Conflict(
                "Git checkout changed during materialization verification",
            ));
        }
        Ok(repo)
    }

    /// Verify an already-empty private layout for metadata-only final
    /// detachment. Both the old source and layout must be independently
    /// authorized; the host excludes all physical aliases, mounts and
    /// other writers through commit. Neither of these pins is authority.
    /// Never unlink a worktree, retire backing objects or change the layout.
    pub fn verify_source_free_layout(
        &self,
        source: &GitSourceLocation,
        binding: &SourceBinding,
        layout: &GitSourceFreeLayout,
    ) -> Result<(Repository, aw_platform::DirectoryIdentity)> {
        let root = &layout.root;
        let overlaps = |path: &Path| root.starts_with(path) || path.starts_with(root);
        if source.name != binding.name
            || !root.is_absolute()
            || root.parent().is_none()
            || overlaps(&source.repository)
        {
            return Err(Error::Denied(
                "source-free layout overlaps or differs from approved source",
            ));
        }
        aw_platform::validate_private_dir(root)?;
        let pin = aw_platform::DirectoryIdentity::open(root)?;
        if pin.identity()? != layout.identity || root.canonicalize()? != *root {
            return Err(Error::Conflict(
                "approved source-free layout identity changed",
            ));
        }
        let repo =
            self.verify_materialization(binding, &source.repository, source.repository_identity)?;
        let identity = repo
            .identity
            .as_ref()
            .ok_or(Error::Storage("Git directory identity unavailable"))?;
        for (path, directory) in [
            (&repo.root, &identity.root),
            (&repo.git_dir, &identity.git_dir),
            (&repo.common, &identity.common),
        ] {
            if overlaps(path) || directory.identity()? == layout.identity {
                return Err(Error::Denied("source-free layout overlaps Git backing"));
            }
        }
        if fs::read_dir(root)?.next().transpose()?.is_some() || !pin.is_current(root)? {
            return Err(Error::Conflict(
                "approved source-free layout is not empty or changed",
            ));
        }
        repo.validate_binding().map_err(git_error)?;
        Ok((repo, pin))
    }

    /// Read-only planning. Persist this exact descriptor in the existing
    /// operation receipt before executing. The checkpoint ID is owner-minted.
    pub fn plan_capture(
        &self,
        binding: &SourceBinding,
        checkpoint_id: &str,
        prepare_id: &str,
    ) -> Result<PreparedSourceOperation> {
        let repo = self.binding_repository(binding)?;
        Self::plan_capture_in(&repo, binding, checkpoint_id, prepare_id)
    }

    /// Read-only planning at the exact independently authorized checkout.
    pub fn plan_capture_approved(
        &self,
        location: &GitSourceLocation,
        binding: &SourceBinding,
        checkpoint_id: &str,
        prepare_id: &str,
    ) -> Result<PreparedSourceOperation> {
        if location.name != binding.name {
            return Err(Error::Denied("Git capture approval names another source"));
        }
        let repo = self.verify_materialization(
            binding,
            &location.repository,
            location.repository_identity,
        )?;
        Self::plan_capture_in(&repo, binding, checkpoint_id, prepare_id)
    }

    /// Validate original descriptor identity before probing any persisted
    /// checkout locator. A later inspection/cleanup must use this same
    /// descriptor and current independent physical/provider authority.
    pub fn verify_capture_location(
        &self,
        location: &GitSourceLocation,
        binding: &SourceBinding,
        checkpoint_id: &str,
        prepared: &PreparedSourceOperation,
    ) -> Result<()> {
        let plan = CapturePlan::decode(prepared)?;
        if location.name != binding.name
            || plan.binding != *binding
            || plan.checkpoint_id != checkpoint_id
        {
            return Err(Error::Denied(
                "Git capture descriptor differs from approved source",
            ));
        }
        self.verify_materialization(binding, &location.repository, location.repository_identity)?;
        Ok(())
    }

    fn plan_capture_in(
        repo: &Repository,
        binding: &SourceBinding,
        checkpoint_id: &str,
        prepare_id: &str,
    ) -> Result<PreparedSourceOperation> {
        validate_checkpoint_id(checkpoint_id)?;
        let reference = retention_ref(checkpoint_id, &binding.name);
        if retained_commit(repo, &reference)?.is_some() {
            return Err(Error::Conflict(
                "Git retention identity already exists; inspect its operation",
            ));
        }
        let snapshot = Snapshot::read(repo, false)?;
        verify_commit_tree(repo, &snapshot.base)?;
        CapturePlan {
            binding: binding.clone(),
            checkpoint_id: checkpoint_id.into(),
            base: snapshot.base,
            observation: Some(CaptureObservation {
                tree: snapshot.tree.fingerprint(),
                status: snapshot.status,
            }),
        }
        .prepare(prepare_id)
    }

    /// Execute only a durably Prepared, first-attempt operation under the
    /// caller's source barrier. A lost response must go to inspect, not here.
    pub fn execute_capture(&self, prepared: &PreparedSourceOperation) -> Result<GitSourceAnchor> {
        let plan = CapturePlan::decode(prepared)?;
        let repo = self.binding_repository(&plan.binding)?;
        PrivateIndexes::require_absent(&repo, &prepared.descriptor.prepared_identity)?;
        let reference = retention_ref(&plan.checkpoint_id, &plan.binding.name);
        if retained_commit(&repo, &reference)?.is_some() {
            return Err(Error::Conflict(
                "Git capture already has retention; inspect the Prepared operation",
            ));
        }
        let captured = if plan.observation.is_some() {
            let before = Snapshot::read(&repo, false)?;
            plan.check_observation(&before)?;
            verify_commit_tree(&repo, &plan.base)?;
            if before.clean() {
                plan.base.clone()
            } else {
                drop(before);
                let indexes =
                    PrivateIndexes::create(&repo, &prepared.descriptor.prepared_identity)?;
                let first = Snapshot::read(&repo, true)?;
                plan.check_observation(&first)?;
                let first_tree = first.write_tree(&repo, &indexes.index(1))?;
                drop(first);
                let second = Snapshot::read(&repo, true)?;
                plan.check_observation(&second)?;
                let second_tree = second.write_tree(&repo, &indexes.index(2))?;
                if first_tree != second_tree {
                    return Err(Error::Conflict(
                        "Git private-index capture changed between passes",
                    ));
                }
                let captured = write_synthetic(
                    &repo,
                    &first_tree,
                    &plan.base,
                    &prepared.descriptor.prepared_identity,
                )?;
                indexes.finish()?;
                captured
            }
        } else {
            if legacy_clean_head(&repo)? != plan.base {
                return Err(Error::Conflict(
                    "Git source changed after capture preparation",
                ));
            }
            verify_commit_tree(&repo, &plan.base)?;
            plan.base.clone()
        };
        let anchor = plan.anchor(captured);
        // Create only. Failed or lost ref publication is inspected, not retried.
        let absent = "0".repeat(plan.base.len());
        run(
            &repo,
            &[
                "-c",
                "core.logAllRefUpdates=false",
                "update-ref",
                "--no-deref",
                &reference,
                &anchor.captured_commit,
                &absent,
            ],
        )
        .map_err(|_| {
            Error::Conflict("Git retention outcome uncertain; inspect the Prepared operation")
        })?;
        verify_prepared_anchor(&repo, &plan, prepared, &anchor)?;
        Ok(anchor)
    }

    /// Inspect exactly the prepared retention identity; no creation, retry,
    /// deletion or reinterpretation. An absent ref alone does not prove that a
    /// prior effect never happened (e.g. it could have been removed).
    pub fn inspect_capture(
        &self,
        prepared: &PreparedSourceOperation,
    ) -> Result<RecoveryInspection<GitSourceAnchor>> {
        let plan = CapturePlan::decode(prepared)?;
        let recovered = (|| {
            let repo = self.binding_repository(&plan.binding)?;
            PrivateIndexes::require_absent(&repo, &prepared.descriptor.prepared_identity)?;
            let captured = retained_commit(
                &repo,
                &retention_ref(&plan.checkpoint_id, &plan.binding.name),
            )?
            .ok_or(Error::Conflict("Git retention reference unavailable"))?;
            let anchor = plan.anchor(captured);
            verify_prepared_anchor(&repo, &plan, prepared, &anchor)?;
            Ok::<_, Error>(anchor)
        })();
        let Ok(anchor) = recovered else {
            return Ok(RecoveryInspection::Unknown);
        };
        // The commit OID is immutable content evidence, NOT an immutable
        // lease on the ref. The AW owner must pin retention and hold its
        // source mutation/cleanup barrier through the publication transaction.
        let evidence = ExternalEvidence::immutable(
            "git_commit",
            format!("{}:{}", anchor.source_ref, anchor.captured_commit),
        )?;
        RecoveryInspection::completed(anchor, evidence)
    }

    /// Recheck the exact capture boundary and retained object before the
    /// caller's final commit; the caller must still hold its live AW barrier.
    pub fn revalidate_capture(
        &self,
        prepared: &PreparedSourceOperation,
        anchor: &GitSourceAnchor,
    ) -> Result<()> {
        let plan = CapturePlan::decode(prepared)?;
        let repo = self.binding_repository(&plan.binding)?;
        PrivateIndexes::require_absent(&repo, &prepared.descriptor.prepared_identity)?;
        if plan.observation.is_some() {
            plan.check_observation(&Snapshot::read(&repo, false)?)?;
        } else if legacy_clean_head(&repo)? != plan.base {
            return Err(Error::Conflict("Git source changed after capture"));
        }
        verify_prepared_anchor(&repo, &plan, prepared, anchor)
    }

    /// Reconcile an unpublished capture, under the original operation's
    /// complete source fence and independent host cleanup authority. A
    /// retained ref must match the original descriptor, never an inferred
    /// current HEAD. Absent retention is a valid cleanup observation, not
    /// proof that capture never ran. Reconcile only proven private index custody.
    pub fn release_prepared_capture(&self, prepared: &PreparedSourceOperation) -> Result<()> {
        let plan = CapturePlan::decode(prepared)?;
        let repo = self.binding_repository(&plan.binding)?;
        let reference = retention_ref(&plan.checkpoint_id, &plan.binding.name);
        let anchor = retained_for_release(&repo, &reference)?.map(|captured| plan.anchor(captured));
        if let Some(anchor) = &anchor {
            verify_prepared_anchor(&repo, &plan, prepared, anchor)?;
        }
        PrivateIndexes::reconcile(&repo, &prepared.descriptor.prepared_identity)?;
        if let Some(anchor) = &anchor {
            release_exact_retention(&repo, anchor)?;
        }
        PrivateIndexes::require_absent(&repo, &prepared.descriptor.prepared_identity)
    }

    /// Reconcile the private retention of an already-retired checkpoint.
    /// The trusted host independently authorizes this repository and holds
    /// the source/retention fence (including other live dependencies).
    /// Never delete a branch, worktree, object or changed reference.
    ///
    /// Inspect first, then conditional delete of the exact retained OID.
    /// Absence is a successful retirement observation, unlike capture.
    pub fn release_retired_anchor(
        &self,
        repository: &Path,
        anchor: &GitSourceAnchor,
    ) -> Result<()> {
        self.release_retired_anchor_pinned(&self.repository(repository)?, anchor)
    }

    /// Use the original checked repository object rather than rediscovering
    /// a path after whole-set authorization. Physical/provider exclusion
    /// remains the caller's live fence, not the directory observations.
    pub fn release_retired_anchor_pinned(
        &self,
        repo: &Repository,
        anchor: &GitSourceAnchor,
    ) -> Result<()> {
        anchor.validate()?;
        if repo.git() != self.git || repository_stamps(repo)?.0 != anchor.source_ref {
            return Err(Error::Conflict("retired Git anchor repository changed"));
        }
        release_exact_retention(repo, anchor)
    }

    /// Check the exact approved repository against a retained anchor's
    /// stable source identity, without requiring the retention to exist.
    /// This supports reconciliation after a prior successful release.
    pub fn verify_anchor_location(
        &self,
        location: &GitSourceLocation,
        anchor: &GitSourceAnchor,
    ) -> Result<()> {
        self.pin_anchor_location(location, anchor).map(|_| ())
    }

    pub fn pin_anchor_location(
        &self,
        location: &GitSourceLocation,
        anchor: &GitSourceAnchor,
    ) -> Result<Repository> {
        anchor.validate()?;
        if location.name != anchor.name {
            return Err(Error::Denied("Git retention approval names another source"));
        }
        let pin = pin_checkout(&location.repository, location.repository_identity)?;
        let repo = self.repository(&location.repository)?;
        if repo.root() != location.repository
            || repo.root_identity().map_err(git_error)? != location.repository_identity
            || !pin.is_current(&location.repository)?
            || repository_stamps(&repo)?.0 != anchor.source_ref
        {
            return Err(Error::Conflict(
                "Git retention approval differs from original source",
            ));
        }
        Ok(repo)
    }

    /// Read-only retention validation independent of the current HEAD. A
    /// different authorized checkout may access the same object database.
    pub fn verify_anchor(&self, repository: &Path, anchor: &GitSourceAnchor) -> Result<()> {
        verify_retained(&self.repository(repository)?, anchor).map(|_| ())
    }
}
