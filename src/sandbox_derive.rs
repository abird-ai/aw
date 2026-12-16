//! Explicit offline same-Project Git Sandbox derivation. All construction,
//! source claims, recovery and publication remain with the original owner.
use crate::git_maintenance::{
    canonical_private_directory, open_private_approval, overlaps, pin_named_layout,
    require_existing_store, require_named_destination, require_store_scope,
    validate_named_locations, PinnedGitLayout,
};
use crate::private_approval::ApprovalLease;
use aw::{Error, PrincipalId, Result};
use aw_agent_core::{CheckpointPolicy, DriverKey, SourceName};
use aw_git::{
    source_driver::{GitSourceDriver, GitSourceLocation, WorktreeHandoff},
    RepoPath,
};
use aw_host::source_checkpoint::{GitCheckpointRestoreHost, GitRestoreFence};
use aw_platform::DirectoryIdentity;
use aw_store::{
    SandboxCreateSources, SandboxLifecycle, SandboxSnapshot, SessionBinding, SessionStore,
    VersionedSourceBinding,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[derive(clap::Args, Debug)]
pub(crate) struct Args {
    /// Existing private Store directory.
    #[arg(long = "state-dir")]
    state_dir: PathBuf,
    /// Private host approval; exclude other users of the parent, Git backing
    /// and destination throughout construction and any interruption.
    approval: PathBuf,
    /// Exact canonical same-Project parent Sandbox.
    parent: String,
    /// Stable original invocation identity (retain for recovery).
    request_id: String,
    /// Inspect and publish the original prepared child, never derive again.
    #[arg(long = "agent-recover", conflicts_with = "abandon")]
    recover: bool,
    /// Reconcile only the original unpublished child and its private custody.
    #[arg(long = "agent-abandon", conflicts_with = "recover")]
    abandon: bool,
    /// Inspect the original authenticated stdio RPC request ID instead of
    /// the standalone CLI namespace. Requires recovery or abandonment.
    #[arg(long = "rpc-request")]
    rpc_request: bool,
    /// Show the exact approved source selection and diffs without creating a Sandbox.
    #[arg(long, conflicts_with_all = ["recover", "abandon", "rpc_request", "review_digest"])]
    review: bool,
    /// Confirm the exact digest returned by --review for this original request.
    #[arg(long, conflicts_with_all = ["recover", "abandon", "rpc_request"])]
    review_digest: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    version: u16,
    store_directory: PathBuf,
    store_id: String,
    store_generation: u64,
    manager: PrincipalId,
    parent: String,
    parent_rev: u64,
    binding: SessionBinding,
    destination_identity: (u64, u64),
    repositories: Vec<GitSourceLocation>,
    // Presence selects reviewed derivation; never fall back to ordinary capture.
    #[serde(default)]
    reviewed_sources: Option<Vec<ReviewSelection>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewSelection {
    name: SourceName,
    // Explicit literal UTF-8 repository-relative paths; empty means tracked only.
    selected_untracked: Vec<String>,
}

struct Approval {
    config: Config,
    directory: PathBuf,
    parent_root: PathBuf,
    _lease: ApprovalLease,
}

impl Approval {
    fn open(store: &SessionStore, actor: &PrincipalId, parent: &str, path: &Path) -> Result<Self> {
        let directory = path
            .parent()
            .ok_or(Error::Denied("derive approval directory required"))?;
        let (lease, mut config): (_, Config) = open_private_approval(path)?;
        if config.version != 1
            || &config.manager != actor
            || config.parent != parent
            || config.parent_rev == 0
        {
            return Err(Error::Denied(
                "derive approval differs from host manager or parent",
            ));
        }
        require_store_scope(
            store,
            &config.store_directory,
            &config.store_id,
            config.store_generation,
        )?;
        let root = &config.binding.tool_root;
        let snapshot = store.sandbox_get(actor, parent)?;
        if snapshot.canonical_ref != parent
            || snapshot.rev != config.parent_rev
            || snapshot.lifecycle != SandboxLifecycle::Open
        {
            return Err(Error::Conflict("approved parent Sandbox changed"));
        }
        // First cut: complete named Git sources in a private root and a
        // separate fresh named-child layout. No linked checkout or arbitrary
        // overlapping parent layout is admitted by this offline host.
        let parent_root = snapshot.tool_root;
        require_named_destination(
            root,
            &config.binding.working_directory,
            &config.store_directory,
            directory,
        )?;
        if snapshot.working_directory != parent_root
            || !parent_root.is_absolute()
            || parent_root.parent().is_none()
            || overlaps(root, &parent_root)
            || overlaps(&parent_root, directory)
            || overlaps(&parent_root, &config.store_directory)
        {
            return Err(Error::Denied(
                "derive requires disjoint private named layouts",
            ));
        }
        validate_named_locations(&mut config.repositories)?;
        if config.repositories.is_empty()
            || config.repositories.len() != snapshot.sources.len()
            || config
                .repositories
                .iter()
                .zip(&snapshot.sources)
                .any(|(location, source)| {
                    location.name != source.name
                        || !(config.repositories.len() == 1 && location.repository == parent_root
                            || location.repository == parent_root.join(location.name.as_str()))
                })
        {
            return Err(Error::Denied(
                "derive approval must cover the complete named parent layout",
            ));
        }
        if let Some(selections) = &mut config.reviewed_sources {
            selections.sort_unstable_by(|a, b| a.name.as_str().cmp(b.name.as_str()));
            if selections.len() != config.repositories.len()
                || selections
                    .iter()
                    .zip(&config.repositories)
                    .any(|(selection, location)| selection.name != location.name)
            {
                return Err(Error::Denied(
                    "reviewed selection must cover the complete named source set",
                ));
            }
        }
        Ok(Self {
            config,
            directory: directory.to_owned(),
            parent_root,
            _lease: lease,
        })
    }

    fn fence(
        &self,
        layout: &SessionBinding,
        input: SandboxCreateSources<'_>,
        recovery: bool,
    ) -> Result<PinnedGitLayout<'_>> {
        let SandboxCreateSources::Parent(bindings) = input else {
            return Err(Error::Denied("derive cannot substitute a baseline"));
        };
        self.parent_fence(layout, bindings, recovery)
    }

    fn review_plans<'a>(
        &'a self,
        store: &SessionStore,
        actor: &PrincipalId,
        request_id: &str,
    ) -> Result<(Vec<WorktreeHandoff>, PinnedGitLayout<'a>)> {
        let c = &self.config;
        let selections = c.reviewed_sources.as_ref().ok_or(Error::Denied(
            "review requires explicit reviewed_sources in the private approval",
        ))?;
        let handle = store.source_driver_handle::<GitSourceDriver>(&DriverKey::builtin("git")?)?;
        let driver = store.source_driver(&handle)?;
        store.sandbox_review_derive_exact(
            actor,
            project(&c.parent)?,
            &c.parent,
            c.parent_rev,
            &c.binding,
            request_id,
            |bindings| {
                let fence = self.parent_fence(&c.binding, bindings, false)?;
                let plans = bindings
                    .iter()
                    .zip(fence.locations())
                    .zip(selections)
                    .map(|((source, location), selection)| {
                        let repo = driver.verify_materialization(
                            &source.binding,
                            &location.repository,
                            location.repository_identity,
                        )?;
                        let paths = selection
                            .selected_untracked
                            .iter()
                            .map(|path| {
                                RepoPath::new(path.as_bytes().to_vec())
                                    .map_err(|_| Error::Denied("invalid selected untracked path"))
                            })
                            .collect::<Result<Vec<_>>>()?;
                        WorktreeHandoff::plan(&repo, &location.target, &paths)
                    })
                    .collect::<Result<Vec<_>>>()?;
                Ok((plans, fence))
            },
        )
    }

    fn review_digest(&self, request_id: &str, plans: &[WorktreeHandoff]) -> Result<String> {
        let c = &self.config;
        let identities: Vec<_> = plans.iter().map(WorktreeHandoff::identity).collect();
        let encoded = serde_json::to_vec(&(
            &c.store_id,
            c.store_generation,
            &c.manager,
            &c.parent,
            c.parent_rev,
            &c.binding,
            c.destination_identity,
            request_id,
            identities,
        ))
        .map_err(|_| Error::Storage("cannot encode reviewed Git identity"))?;
        let mut hash = Sha256::new();
        hash.update(b"aw-cli-reviewed-derive-v1\0");
        hash.update(encoded);
        Ok(format!("{:x}", hash.finalize()))
    }

    fn parent_fence(
        &self,
        layout: &SessionBinding,
        bindings: &[VersionedSourceBinding],
        recovery: bool,
    ) -> Result<PinnedGitLayout<'_>> {
        let c = &self.config;
        let git = DriverKey::builtin("git")?;
        if layout != &c.binding
            || bindings.len() != c.repositories.len()
            || bindings
                .iter()
                .zip(&c.repositories)
                .any(|(source, location)| {
                    source.binding.name != location.name
                        || source.binding.driver != git
                        || source.binding.checkpoint_policy != CheckpointPolicy::Required
                })
        {
            return Err(Error::Denied(
                "derive approval differs from exact original Git sources",
            ));
        }
        canonical_private_directory(&self.parent_root)?;
        let parent = DirectoryIdentity::open(&self.parent_root)?;
        if parent.identity()? == c.destination_identity {
            return Err(Error::Denied("derived layout aliases the parent"));
        }
        let mut fence = pin_named_layout(
            &self._lease,
            &layout.tool_root,
            c.destination_identity,
            &c.repositories,
            &[&c.store_directory, &self.directory],
            recovery,
        )?;
        fence.retain_directory(parent);
        Ok(fence)
    }
}

fn project(parent: &str) -> Result<&str> {
    parent
        .rsplit_once("/s:")
        .map(|(project, _)| project)
        .ok_or(Error::Denied("derive requires canonical parent Sandbox"))
}

fn review(
    store: &SessionStore,
    actor: &PrincipalId,
    approval: &Path,
    parent: &str,
    request_id: &str,
) -> Result<serde_json::Value> {
    if store
        .sandbox_replay_create(actor, project(parent)?, Some(parent), request_id)?
        .is_some()
    {
        return Err(Error::Conflict("Sandbox derivation already published"));
    }
    let approval = Approval::open(store, actor, parent, approval)?;
    let (plans, fence) = approval.review_plans(store, actor, request_id)?;
    let mut remaining = aw_git::MAX_PATCH_BYTES;
    let mut sources = Vec::with_capacity(plans.len());
    for (plan, location) in plans.iter().zip(fence.locations()) {
        let reviews = plan.reviews()?;
        let mut changes = Vec::with_capacity(reviews.len());
        for review in reviews {
            remaining = remaining
                .checked_sub(review.patch().len())
                .ok_or(Error::Limit("Git review exceeds aggregate patch budget"))?;
            if review.truncated_display {
                return Err(Error::Limit(
                    "Git review display is truncated; use a narrower approved source",
                ));
            }
            changes.push(serde_json::json!({
                "id": review.id, "basis": review.basis, "path": review.path_label,
                "change": review.change, "binary": review.binary, "lines": review.lines,
            }));
        }
        sources.push(serde_json::json!({
            "name": location.name, "repository": location.repository,
            "target": location.target, "base": plan.base(),
            "selected_untracked": plan.selected_untracked().iter().map(RepoPath::label).collect::<Vec<_>>(),
            "staged": plan.staged_fingerprint(), "working": plan.working_fingerprint(),
            "changes": changes,
        }));
    }
    Ok(serde_json::json!({
        "review_digest": approval.review_digest(request_id, &plans)?,
        "parent": approval.config.parent, "parent_rev": approval.config.parent_rev,
        "sources": sources,
    }))
}

pub(crate) fn derive<'p>(
    store: &SessionStore,
    actor: impl Into<aw_store::SourceCaller<'p>>,
    approval: &Path,
    parent: &str,
    request_id: &str,
    recover: bool,
) -> Result<SandboxSnapshot> {
    derive_with_review(store, actor, approval, parent, request_id, recover, None)
}

fn derive_with_review<'p>(
    store: &SessionStore,
    caller: impl Into<aw_store::SourceCaller<'p>>,
    approval: &Path,
    parent: &str,
    request_id: &str,
    recover: bool,
    review_digest: Option<&str>,
) -> Result<SandboxSnapshot> {
    let caller = caller.into();
    let actor = caller.actor();
    let project = project(parent)?;
    // Semantic replay is the original project/from/request identity. The
    // layout and parent revision are independently selected host inputs.
    let replay = if recover {
        store.sandbox_replay_recovered_create(actor, project, Some(parent), request_id)?
    } else {
        store.sandbox_replay_create(caller, project, Some(parent), request_id)?
    };
    if let Some(result) = replay {
        return Ok(result);
    }
    let approval = Approval::open(store, actor, parent, approval)?;
    let c = &approval.config;
    let handle = store.source_driver_handle::<GitSourceDriver>(&DriverKey::builtin("git")?)?;
    let host = GitCheckpointRestoreHost::new(store, &handle);
    if recover {
        host.resume_sandbox_derive_exact(
            actor,
            project,
            parent,
            request_id,
            &c.binding,
            c.parent_rev,
            |layout, input, _| approval.fence(layout, input, true),
        )
    } else if c.reviewed_sources.is_some() {
        let digest = review_digest.ok_or(Error::Denied(
            "reviewed derivation requires --review-digest",
        ))?;
        let (plans, _fence) = approval.review_plans(store, actor, request_id)?;
        if digest != approval.review_digest(request_id, &plans)? {
            return Err(Error::Conflict("Git review changed; review again"));
        }
        host.derive_reviewed_sandbox_exact(
            caller,
            project,
            parent,
            request_id,
            c.parent_rev,
            &plans,
            || Ok(c.binding.clone()),
            |layout, bindings| approval.parent_fence(layout, bindings, false),
        )
    } else {
        if review_digest.is_some() {
            return Err(Error::Denied(
                "review digest requires explicit reviewed_sources",
            ));
        }
        host.derive_sandbox_exact(
            caller,
            project,
            parent,
            request_id,
            c.parent_rev,
            || Ok(c.binding.clone()),
            |layout, bindings| approval.parent_fence(layout, bindings, false),
        )
    }
}

pub(crate) fn abandon(
    store: &SessionStore,
    actor: &PrincipalId,
    approval: &Path,
    parent: &str,
    request_id: &str,
) -> Result<()> {
    let project = project(parent)?;
    if store.sandbox_replay_abandoned_create(actor, project, Some(parent), request_id)? {
        return Ok(());
    }
    let approval = Approval::open(store, actor, parent, approval)?;
    let c = &approval.config;
    let handle = store.source_driver_handle::<GitSourceDriver>(&DriverKey::builtin("git")?)?;
    GitCheckpointRestoreHost::new(store, &handle).abandon_sandbox_derive_exact(
        actor,
        project,
        parent,
        request_id,
        &c.binding,
        c.parent_rev,
        |input, _| approval.fence(&c.binding, input, true),
    )
}

pub(crate) fn run(args: Args) -> Result<u8> {
    let id = crate::source_construction_rpc::Operation::SandboxDerive.offline_id(
        &args.request_id,
        args.rpc_request,
        args.recover || args.abandon,
    )?;
    let actor = PrincipalId::new(aw_platform::local_principal()?)?;
    require_existing_store(&args.state_dir)?;
    let store = aw::sessions::open_sqlite_owner(&args.state_dir)?;

    if args.review {
        super::print_json(&review(&store, &actor, &args.approval, &args.parent, &id)?)?;
    } else if args.abandon {
        abandon(&store, &actor, &args.approval, &args.parent, &id)?;
        super::print_json(&serde_json::json!({"status":"rejected"}))?;
    } else {
        let result = derive_with_review(
            &store,
            &actor,
            &args.approval,
            &args.parent,
            &id,
            args.recover,
            args.review_digest.as_deref(),
        )?;
        super::print_json(&super::sandbox_snapshot_value(&result, true))?;
    }
    Ok(0)
}
