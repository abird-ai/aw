//! Explicit offline Git checkpoint capture. The configured native approval
//! is only the source selection. Invoking this separate trusted operator
//! command authorizes the exact Git administrative effect, not Agent tools.
use crate::git_maintenance::{
    canonical_private_directory, lock_private_approval, overlaps, pin_private_checkout,
    require_existing_store,
};
use crate::private_approval::ApprovalLease;
use aw::{Error, PrincipalId, Result};
use aw_agent_core::{DriverKey, SourceName};
use aw_git::source_driver::{GitSourceDriver, GitSourceLocation};
use aw_host::{
    source_approval::{NativeSourceApproval, NativeSourceApprovalGuard},
    source_checkpoint::{abandon_git_capture_exact, GitCheckpointCaptureHost, GitSourceFence},
    source_git::GitNativeSourceResolver,
};
use aw_platform::DirectoryIdentity;
use aw_store::{
    CheckpointCaptureRequest, CheckpointCaptureSelection, CheckpointSnapshot, SessionStore,
    VersionedSourceBinding,
};
use std::path::{Path, PathBuf};

#[derive(clap::Args, Debug)]
pub(crate) struct Args {
    /// Existing private Store directory.
    #[arg(long = "state-dir")]
    state_dir: PathBuf,
    /// Canonical private directory containing git-native.json.
    /// The operator independently authorizes Git administration and excludes
    /// all external writers, aliases and other users through settlement.
    approval_root: PathBuf,
    /// Exact canonical Agent, not a contextual alias.
    agent: String,
    /// Stable original invocation identity (retain for recovery).
    request_id: String,
    /// Select named sources (default: all required sources).
    #[arg(long = "agent-source")]
    sources: Vec<String>,
    /// Optional checkpoint note, part of the original request semantics.
    #[arg(long = "agent-note")]
    note: Option<String>,
    /// Inspect/publish the exact original prepared capture; never recapture.
    #[arg(long = "agent-recover", conflicts_with = "abandon")]
    recover: bool,
    /// Reconcile only the original unpublished capture; never remove a live checkpoint.
    #[arg(long = "agent-abandon", conflicts_with = "recover")]
    abandon: bool,
    /// Inspect the original authenticated stdio RPC request ID instead of
    /// the standalone CLI namespace. Requires recovery or abandonment.
    #[arg(long = "rpc-request")]
    rpc_request: bool,
}

struct Fence {
    _guard: NativeSourceApprovalGuard,
    _approval: NativeSourceApproval,
    locations: Vec<GitSourceLocation>,
    _pins: Vec<DirectoryIdentity>,
    _lease: ApprovalLease,
}

impl GitSourceFence for Fence {
    fn locations(&self) -> &[GitSourceLocation] {
        &self.locations
    }
}

fn authorize_capture(
    store: &SessionStore,
    resolver: &GitNativeSourceResolver,
    actor: &PrincipalId,
    reference: &str,
    root: &Path,
    bindings: &[VersionedSourceBinding],
) -> Result<Fence> {
    canonical_private_directory(root)?;
    let state = store
        .directory()
        .ok_or(Error::Denied("capture requires durable state"))?;
    if overlaps(root, state)
        || DirectoryIdentity::open(root)?.identity()?
            == DirectoryIdentity::open(state)?.identity()?
    {
        return Err(Error::Denied("capture approval overlaps Store state"));
    }
    let lease = lock_private_approval(&root.join("git-native.json"))?;
    // Explicit offline host authority includes Git administration; native
    // read/write ceilings alone do not grant retention mutation. Check the
    // exact selected binding set before any physical probes or provisioning.
    let (approval, (locations, pins)) =
        resolver.provision_configured_approval_with(actor, root, |_, spec, current| {
            if &spec.actor != actor || spec.agent_ref != reference || current != bindings {
                return Err(Error::Denied(
                    "capture approval differs from exact original Agent or sources",
                ));
            }
            let mut pins = Vec::with_capacity(spec.directories.len() * 3);
            let locations = spec
                .directories
                .iter()
                .map(|directory| {
                    pins.extend(pin_private_checkout(&directory.location, &[state, root])?);
                    Ok(directory.location.clone())
                })
                .collect::<Result<Vec<_>>>()?;
            Ok((locations, pins))
        })?;
    let guard = approval.read()?;
    Ok(Fence {
        _guard: guard,
        _approval: approval,
        locations,
        _pins: pins,
        _lease: lease,
    })
}

pub(crate) enum Capture<'a> {
    Create(Option<aw_store::CheckpointCreateScope<'a>>),
    Recover,
}

pub(crate) fn capture<'p>(
    store: &SessionStore,
    caller: impl Into<aw_store::SourceCaller<'p>>,
    root: &Path,
    request: &CheckpointCaptureRequest<'_>,
    request_id: &str,
    mode: Capture<'_>,
) -> Result<CheckpointSnapshot> {
    let caller = caller.into();
    let actor = caller.actor();
    // Replay before resolving context, a driver or any physical path.
    let replay = match &mode {
        Capture::Create(scope) => {
            let result = store.checkpoint_replay_capture(
                actor,
                request.reference,
                request.selection.clone(),
                request.note,
                request_id,
            )?;
            if let (Some(scope), Some(snapshot)) = (scope, &result) {
                scope.require_project(&snapshot.source_agent_ref)?;
            }
            result
        }
        Capture::Recover => {
            store.checkpoint_replay_recovered_capture(actor, request, request_id)?
        }
    };
    if let Some(snapshot) = replay {
        return Ok(snapshot);
    }
    // Recovery has already authenticated the original canonical Agent.
    // A fresh contextual ref is resolved only by the Store planner below.
    if matches!(mode, Capture::Recover) {
        store.sandbox_preflight_source_approval(actor, actor, request.reference)?;
    }
    let handle = store.source_driver_handle::<GitSourceDriver>(&DriverKey::builtin("git")?)?;
    let resolver = GitNativeSourceResolver::new(store.clone(), handle.clone())?;
    let host = GitCheckpointCaptureHost::new(store, &handle);
    match mode {
        Capture::Recover => host.resume_exact(actor, request, request_id, |bindings, _| {
            authorize_capture(store, &resolver, actor, request.reference, root, bindings)
        }),
        Capture::Create(scope) => host.capture_new(
            caller,
            scope,
            request.clone(),
            request_id,
            |agent, bindings| {
                store.sandbox_preflight_source_approval(actor, actor, agent)?;
                authorize_capture(store, &resolver, actor, agent, root, bindings)
            },
        ),
    }
}

/// Explicit offline cleanup authority, separate from capture and native
/// tool access. The original receipt resolves the exact private effects.
pub(crate) fn abandon(
    store: &SessionStore,
    actor: &PrincipalId,
    root: &Path,
    request: &CheckpointCaptureRequest<'_>,
    request_id: &str,
) -> Result<()> {
    abandon_git_capture_exact(store, actor, request, request_id, |bindings, _| {
        store.sandbox_preflight_source_approval(actor, actor, request.reference)?;
        let handle = store.source_driver_handle::<GitSourceDriver>(&DriverKey::builtin("git")?)?;
        let resolver = GitNativeSourceResolver::new(store.clone(), handle)?;
        authorize_capture(store, &resolver, actor, request.reference, root, bindings)
    })
}

pub(crate) fn run(args: Args) -> Result<u8> {
    let request_id = crate::source_construction_rpc::Operation::CheckpointCapture.offline_id(
        &args.request_id,
        args.rpc_request,
        args.recover || args.abandon,
    )?;
    let actor = PrincipalId::new(aw_platform::local_principal()?)?;
    require_existing_store(&args.state_dir)?;
    let selection = if args.sources.is_empty() {
        CheckpointCaptureSelection::Auto
    } else {
        CheckpointCaptureSelection::Named(
            args.sources
                .into_iter()
                .map(SourceName::new)
                .collect::<Result<Vec<_>>>()?,
        )
    };
    let request = CheckpointCaptureRequest {
        reference: &args.agent,
        selection,
        note: args.note.as_deref(),
    };
    let store = aw::sessions::open_sqlite_owner(&args.state_dir)?;

    if args.abandon {
        abandon(&store, &actor, &args.approval_root, &request, &request_id)?;
        super::print_json(&serde_json::json!({"status":"rejected"}))?;
        return Ok(0);
    }
    let snapshot = capture(
        &store,
        &actor,
        &args.approval_root,
        &request,
        &request_id,
        if args.recover {
            Capture::Recover
        } else {
            Capture::Create(None)
        },
    )?;
    super::print_json(
        &serde_json::json!({"id":snapshot.id, "lifecycle":snapshot.lifecycle, "source_coverage":snapshot.source_coverage}),
    )?;
    Ok(0)
}
