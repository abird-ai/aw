//! SQLite-backed host composition of a prepared source effect and the
//! original shared Process runtime. No second Process, Job or policy owner.
use crate::source_authority::{LiveSourceTool, SourceToolAuthority};
pub use crate::source_authority::{SourceGraphNodeRecoveryTarget, SourceToolRecoveryTarget};
use aw_agent_core::{
    CancellationToken, Error, PrincipalId, Result, SandboxDriverHandle, SandboxDriverRegistry,
    ToolEffect, ToolSource,
};
use aw_store::{
    PreparedSandboxEffect, SandboxEffectAuthority, SandboxEffectLaunch, SandboxEffectLease,
    SandboxEffectOutcome, SandboxToolRecovery, SandboxToolRecoverySelection, SessionStore,
};
use aw_tools::{
    execution_stop::{Cleanup, StopEvidence},
    filesystem::runner::{ProcessExit, ProcessTerminal},
};
use aw_tools_adapter::process::{
    JobProcessOutputs, PipeLaunchFailure, PipeProcess, PreparedPipeLaunch, ProcessReceipt,
    ProcessReceiptBinding, SpawnOnce,
};
use tokio::time::Instant;

mod job;
pub use job::{
    SigningProcessProjection, SigningSourceProcess, SourceProcessDriver, SourceProcessHost,
};

/// Existing Process consumers use the same source/tool authority composition.
pub type ProcessToolAuthority<A> = SourceToolAuthority<A>;

/// The original Process or its factual launch failure, with common source
/// custody. Keep the actual result by value; no second Process lifecycle.
/// Record the result before settling its source lease.
#[must_use = "retain source custody until the original effect is recorded and settled"]
pub struct SourceProcessStart {
    pub launch: std::result::Result<PipeProcess, PipeLaunchFailure>,
    pub source: SourceProcessLease,
}

/// Only source custody and the original ToolBinding revocation watch.
/// Waiting, stopping, stdin, output and terminal facts remain on PipeProcess.
#[must_use = "settle using the original recorded Process terminal and source quiescence"]
pub struct SourceProcessLease {
    source: SandboxEffectLease,
    tool: LiveSourceTool,
    launch: LaunchEvidence,
}

enum LaunchEvidence {
    Spawned(ProcessReceiptBinding),
    Failed(SandboxEffectOutcome),
}

impl SourceProcessLease {
    /// Compose with the original Process owner's normal cancellation future.
    pub async fn wait_until_not_live(&self) {
        self.tool.wait_until_not_live().await
    }

    /// Call after the original effect owner records the actual launch
    /// failure. Definite no-spawn is neutral; uncertainty stays fenced.
    pub fn settle_after_recorded_failure(self) -> Result<SandboxEffectOutcome> {
        let LaunchEvidence::Failed(outcome) = self.launch else {
            self.source.settle(SandboxEffectOutcome::Unknown)?;
            return Err(Error::Conflict("source Process actually spawned"));
        };
        self.source.settle(outcome)?;
        Ok(outcome)
    }

    /// The original effect owner supplies the receipt from this exact
    /// PipeProcess and an independently proved, permanently quiescent
    /// source scope. Hold the returned driver fence through settlement.
    /// Output completeness and a stop signal are not source proof.
    pub fn settle_after_recorded_terminal<F>(
        self,
        receipt: &ProcessReceipt,
        prove_quiescent: impl FnOnce(&ProcessTerminal) -> Result<F>,
    ) -> Result<SandboxEffectOutcome> {
        if !matches!(&self.launch, LaunchEvidence::Spawned(binding) if binding.matches(receipt)) {
            self.source.settle(SandboxEffectOutcome::Unknown)?;
            return Err(Error::Conflict("receipt belongs to another source Process"));
        }
        settle_terminal(&receipt.terminal, prove_quiescent, |outcome| {
            self.source.settle(outcome)
        })
    }
}

fn launch_outcome(failure: &PipeLaunchFailure) -> SandboxEffectOutcome {
    match failure {
        PipeLaunchFailure::NotStarted(_) => SandboxEffectOutcome::NotStarted,
        PipeLaunchFailure::Unknown(_) => SandboxEffectOutcome::Unknown,
    }
}

/// Factual receipt and independent physical proof are separate. Keep a
/// successful proof's guard alive until the original source owner commits.
fn settle_terminal<F>(
    terminal: &ProcessTerminal,
    prove_quiescent: impl FnOnce(&ProcessTerminal) -> Result<F>,
    settle: impl FnOnce(SandboxEffectOutcome) -> Result<()>,
) -> Result<SandboxEffectOutcome> {
    if terminal.exit == ProcessExit::Unknown
        || !matches!(
            terminal.cleanup,
            Some(Cleanup::Signalled | Cleanup::NoTarget)
        )
        || terminal
            .stop
            .is_some_and(|stop| stop.evidence == StopEvidence::Unknown)
    {
        settle(SandboxEffectOutcome::Unknown)?;
        return Ok(SandboxEffectOutcome::Unknown);
    }
    let proof =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| prove_quiescent(terminal)))
            .map_err(|_| Error::Protocol("source quiescence proof panicked; inspect before retry"))
            .and_then(|proof| proof);
    let outcome = if proof.is_ok() {
        SandboxEffectOutcome::Settled
    } else {
        SandboxEffectOutcome::Unknown
    };
    settle(outcome)?;
    proof.map(|_held| outcome)
}

/// Recover an exact local trusted-host Process effect via its registered
/// original driver and independently authorized physical quiescence fence.
/// The driver must establish permanent quiescence of the original execution
/// scope (including descendants and external handoffs); an absent PID, stop
/// result, or journal terminal alone is never sufficient. This may prove
/// quiescence even when the original command exit remains unknown. It never
/// infers no-start or rewrites history, and cannot launch or replay a Process.
/// A recorded positive fact/terminal release is replayed before acquiring
/// a driver or physical fence, with the same exact original route selection.
pub fn recover_source_process<D, F>(
    store: &SessionStore,
    manager: &PrincipalId,
    target: SourceToolRecoveryTarget<'_>,
    sandbox: &str,
    registry: &SandboxDriverRegistry,
    driver: &SandboxDriverHandle<D>,
    prove_quiescent: impl FnOnce(&D, &SandboxToolRecovery) -> Result<F>,
) -> Result<SandboxEffectOutcome>
where
    D: Send + Sync + 'static,
{
    recover_source_process_in(
        store,
        manager,
        (target, None),
        sandbox,
        registry,
        driver,
        prove_quiescent,
    )
}

/// Independently inspect one original Process Graph node, never the outer
/// constructor or a sibling's receipt. Positive recorded proof replays
/// without a current implementation or physical inspection.
pub fn recover_source_process_graph_node<D, F>(
    store: &SessionStore,
    manager: &PrincipalId,
    target: SourceGraphNodeRecoveryTarget<'_>,
    sandbox: &str,
    registry: &SandboxDriverRegistry,
    driver: &SandboxDriverHandle<D>,
    prove_quiescent: impl FnOnce(&D, &SandboxToolRecovery) -> Result<F>,
) -> Result<SandboxEffectOutcome>
where
    D: SourceProcessDriver,
{
    recover_source_process_in(
        store,
        manager,
        (target.constructor, Some(target.coordinate)),
        sandbox,
        registry,
        driver,
        |implementation, recovery| {
            if recovery
                .node
                .as_ref()
                .is_none_or(|node| node.tool.operation() != implementation.operation())
            {
                return Err(Error::Denied(
                    "registered Process driver differs from original Graph operation",
                ));
            }
            prove_quiescent(implementation, recovery)
        },
    )
}

fn recover_source_process_in<D, F>(
    store: &SessionStore,
    manager: &PrincipalId,
    (target, coordinate): (SourceToolRecoveryTarget<'_>, Option<usize>),
    sandbox: &str,
    registry: &SandboxDriverRegistry,
    driver: &SandboxDriverHandle<D>,
    prove_quiescent: impl FnOnce(&D, &SandboxToolRecovery) -> Result<F>,
) -> Result<SandboxEffectOutcome>
where
    D: Send + Sync + 'static,
{
    let mut held = None;
    let selection = SandboxToolRecoverySelection {
        driver: &driver.descriptor().driver,
        sandbox_ref: Some(sandbox),
        effects: &[ToolEffect::Process],
        source: &ToolSource::trusted_host(),
        execution_site: Some("local"),
    };
    let inspect = |recovery: &SandboxToolRecovery| {
        let implementation = registry.reader()?.get(driver)?;
        let fence = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            prove_quiescent(&implementation, recovery)
        }))
        .map_err(|_| Error::Protocol("source Process recovery proof panicked"))??;
        held = Some((fence, implementation));
        Ok(SandboxEffectOutcome::Settled)
    };
    let result = match coordinate {
        Some(coordinate) => store.sandbox_recover_graph_node_exact(
            manager,
            target.agent_ref,
            target.turn_id,
            target.call_id,
            coordinate,
            selection,
            inspect,
        ),
        None => store.sandbox_recover_tool_source_effect_exact(
            manager,
            target.agent_ref,
            target.turn_id,
            target.call_id,
            selection,
            inspect,
        ),
    };
    drop(held);
    result
}

#[derive(Clone)]
struct SourceProcessControl {
    tool: LiveSourceTool,
    cancellation: CancellationToken,
    abandoned: Option<CancellationToken>,
}

impl SourceProcessControl {
    fn probe(&self) -> impl Fn() -> bool + Send + 'static {
        let cancellation = self.cancellation.clone();
        let abandoned = self.abandoned.clone();
        move || {
            cancellation.is_cancelled()
                || abandoned
                    .as_ref()
                    .is_some_and(CancellationToken::is_cancelled)
        }
    }

    async fn cancelled(&self) {
        tokio::select! {
            _ = self.cancellation.cancelled() => {},
            _ = self.tool.wait_until_not_live() => {},
            _ = async {
                match &self.abandoned {
                    Some(token) => token.cancelled().await,
                    None => std::future::pending().await,
                }
            } => {},
        }
    }
}

async fn spawn_source_process<P, A>(
    launch: PreparedPipeLaunch<P>,
    authority: ProcessToolAuthority<A>,
    boundary: SandboxEffectLaunch,
    deadline: Instant,
    control: &SourceProcessControl,
    outputs: Option<JobProcessOutputs>,
    project: impl FnOnce(SpawnOnce<'_>, (P, ProcessToolAuthority<A>), SandboxEffectLaunch)
        + Send
        + 'static,
) -> std::result::Result<PipeProcess, PipeLaunchFailure>
where
    P: Send + 'static,
    A: SandboxEffectAuthority + Send + 'static,
{
    let check = control.probe();
    let signal = control.clone();
    let launch = launch
        .requiring_containment(authority.process_containment())
        .with_custody(authority);
    // Do not reenter the ToolBinding read lock from the last probe.
    let cancelled = async move { signal.cancelled().await };
    let fence = move |spawn: SpawnOnce<'_>, custody: (P, ProcessToolAuthority<A>)| {
        project(spawn, custody, boundary)
    };
    PipeProcess::spawn_prepared_owned_fenced_until(
        launch, outputs, deadline, check, cancelled, fence,
    )
    .await
}

fn ordinary_projection<P, A: SandboxEffectAuthority>(
    spawn: SpawnOnce<'_>,
    custody: (P, ProcessToolAuthority<A>),
    boundary: SandboxEffectLaunch,
) {
    let _ = boundary.with_source_authority(&custody.1, || {
        spawn.spawn();
        Ok(())
    });
}

fn signing_projection<P, A, S>(
    registry: aw_agent_core::VaultProviderRegistryReader,
    handle: aw_agent_core::VaultProviderHandle<aw_store::SigningVaultProvider<S>>,
    selection: aw_store::SigningProcessProof,
    projection: aw_agent_core::VaultProjection,
) -> impl FnOnce(SpawnOnce<'_>, (P, ProcessToolAuthority<A>), SandboxEffectLaunch) + Send + 'static
where
    P: Send + 'static,
    A: SandboxEffectAuthority + Send + 'static,
    S: aw_store::SecretStore + 'static,
{
    move |mut spawn, custody, boundary| {
        // A refusal leaves the one-shot token unused. The same final
        // source/ToolBinding/Store fence also holds the live provider.
        let _ = aw_store::SigningVaultProvider::with_process_proof_for_projection(
            &registry,
            &handle,
            boundary,
            &custody.1,
            selection,
            projection,
            |proof| {
                // All reserved integration points belong to this provider,
                // not only the selected transport. Reject ambiguous input.
                require_signing_environment(&spawn)?;
                let hex = signing_hex(proof);
                use aw_agent_core::VaultProjection;
                match projection {
                    VaultProjection::Env => spawn.insert_reserved_env(
                        aw_store::SIGNING_PROOF_ENV,
                        std::str::from_utf8(&hex[..64]).expect("ASCII proof"),
                    ),
                    VaultProjection::File => {
                        spawn.insert_reserved_file(aw_store::SIGNING_PROOF_FILE_ENV, &hex)
                    }
                    VaultProjection::Socket => {
                        spawn.insert_reserved_socket(aw_store::SIGNING_PROOF_SOCKET_ENV, &hex)
                    }
                    VaultProjection::Broker => {
                        return Err(Error::Denied("broker is not a Process proof projection"))
                    }
                }
                .map_err(|_| Error::Denied("Vault Process capability unavailable"))?;
                spawn.spawn();
                Ok(())
            },
        );
    }
}

fn require_signing_environment(spawn: &SpawnOnce<'_>) -> Result<()> {
    for name in [
        aw_store::SIGNING_PROOF_ENV,
        aw_store::SIGNING_PROOF_FILE_ENV,
        aw_store::SIGNING_PROOF_SOCKET_ENV,
        aw_store::SIGNING_BROKER_SOCKET_ENV,
    ] {
        spawn
            .require_reserved_env(name)
            .map_err(|_| Error::Denied("reserved Vault projection collision"))?;
    }
    Ok(())
}

fn signing_hex(proof: &[u8; 32]) -> [u8; 65] {
    let mut hex = [b'\n'; 65];
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let (pairs, _) = hex.as_chunks_mut::<2>();
    for (byte, pair) in proof.iter().zip(pairs) {
        pair[0] = DIGITS[(byte >> 4) as usize];
        pair[1] = DIGITS[(byte & 15) as usize];
    }
    hex
}

#[cfg(target_os = "linux")]
fn broker_projection<P, A, S>(
    registry: aw_agent_core::VaultProviderRegistry,
    handle: aw_agent_core::VaultProviderHandle<aw_store::SigningVaultProvider<S>>,
    selection: aw_store::SigningProcessProof,
) -> impl FnOnce(SpawnOnce<'_>, (P, ProcessToolAuthority<A>), SandboxEffectLaunch) + Send + 'static
where
    P: Send + 'static,
    A: SandboxEffectAuthority + Send + 'static,
    S: aw_store::SecretStore + 'static,
{
    move |spawn, custody, boundary| {
        // Retain the actual pins before their authority, exactly as for
        // the original launch. Only this live broker needs shared custody.
        let custody = std::sync::Arc::new(std::sync::Mutex::new(custody));
        let Ok(launch_guard) = custody.lock() else {
            return;
        };
        let live = custody.clone();
        let _ = aw_store::SigningVaultProvider::with_process_broker(
            registry,
            handle,
            boundary,
            &launch_guard.1,
            selection,
            |broker| {
                require_signing_environment(&spawn)?;
                spawn
                    .spawn_with_request_socket(
                        aw_store::SIGNING_BROKER_SOCKET_ENV,
                        move |request, reply| {
                            let denied = || std::io::Error::other("Vault broker request refused");
                            if request != b'S' {
                                return Err(denied());
                            }
                            let held = live.lock().map_err(|_| denied())?;
                            broker
                                .respond(&held.1, |proof| {
                                    reply(&signing_hex(proof)).map_err(|_| {
                                        Error::Denied("Vault broker response unavailable")
                                    })
                                })
                                .map_err(|_| denied())
                        },
                    )
                    .map_err(|_| Error::Denied("Vault broker capability unavailable"))?;
                Ok(())
            },
        );
    }
}

/// Factual original Process result and independent, deferred source
/// settlement. A failed proof write must not erase the OS result.
#[must_use = "record the original Process result and check source quiescence"]
pub struct SourceProcessCompletion {
    pub receipt: std::result::Result<ProcessReceipt, PipeLaunchFailure>,
    pub quiescence: Result<SandboxEffectOutcome>,
}

struct CancelAwaiter(CancellationToken);
impl Drop for CancelAwaiter {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

/// Trusted finite, noninteractive Process execution. The actual Process
/// owner holds source custody through wait/stop/reap and records physical
/// quiescence before returning a result to the original journal owner.
/// Losing the awaiter cancels only this execution, not its parent Turn,
/// and does not abort its settlement task. The reviewed driver must prove
/// permanent source quiescence; a negative Unix group scan is insufficient.
/// No new Job, replay or source-bearing admission is introduced.
pub async fn run_source_process<P, A, F>(
    prepared: PreparedSandboxEffect<'_, PreparedPipeLaunch<P>, ProcessToolAuthority<A>>,
    deadline: Instant,
    cancellation: CancellationToken,
    prove_quiescent: impl FnOnce(&ProcessTerminal) -> Result<F> + Send + 'static,
) -> Result<SourceProcessCompletion>
where
    P: Send + 'static,
    A: SandboxEffectAuthority + Send + 'static,
{
    run_fenced_source_process(
        prepared,
        deadline,
        cancellation,
        None,
        ordinary_projection,
        prove_quiescent,
    )
    .await
}

/// Finite proof-bearing Process. Like the ordinary finite path, the
/// actual worker owns the original lease through wait/stop/reap and
/// deferred settlement even if the result awaiter disappears. Provider
/// withdrawal governs future projections, not already-materialized proof.
pub async fn run_source_process_with_vault<P, A, S, F>(
    prepared: PreparedSandboxEffect<'_, PreparedPipeLaunch<P>, ProcessToolAuthority<A>>,
    deadline: Instant,
    cancellation: CancellationToken,
    registry: aw_agent_core::VaultProviderRegistryReader,
    handle: aw_agent_core::VaultProviderHandle<aw_store::SigningVaultProvider<S>>,
    selection: aw_store::SigningProcessProof,
    prove_quiescent: impl FnOnce(&ProcessTerminal) -> Result<F> + Send + 'static,
) -> Result<SourceProcessCompletion>
where
    P: Send + 'static,
    A: SandboxEffectAuthority + Send + 'static,
    S: aw_store::SecretStore + 'static,
{
    let prepared = prepared.with_vault_projection_claim(selection.projection_claim(
        &handle.descriptor().provider,
        aw_agent_core::VaultProjection::Env,
    )?)?;
    run_fenced_source_process(
        prepared,
        deadline,
        cancellation,
        None,
        signing_projection(
            registry,
            handle,
            selection,
            aw_agent_core::VaultProjection::Env,
        ),
        prove_quiescent,
    )
    .await
}

async fn run_fenced_source_process<P, A, F>(
    prepared: PreparedSandboxEffect<'_, PreparedPipeLaunch<P>, ProcessToolAuthority<A>>,
    deadline: Instant,
    cancellation: CancellationToken,
    outputs: Option<JobProcessOutputs>,
    project: impl FnOnce(SpawnOnce<'_>, (P, ProcessToolAuthority<A>), SandboxEffectLaunch)
        + Send
        + 'static,
    prove_quiescent: impl FnOnce(&ProcessTerminal) -> Result<F> + Send + 'static,
) -> Result<SourceProcessCompletion>
where
    P: Send + 'static,
    A: SandboxEffectAuthority + Send + 'static,
{
    let runtime = crate::source_authority::source_runtime()?;
    let prepared = prepared.into_owned();
    let abandoned = CancellationToken::new();
    let _awaiter = CancelAwaiter(abandoned.clone());
    let worker = runtime.spawn(async move {
        // A task discarded before its first poll must leave no claim.
        let (launch, authority, boundary, source) = prepared.admit_with_launch_authority()?;
        let control = SourceProcessControl {
            tool: authority.tool.clone(),
            cancellation,
            abandoned: Some(abandoned),
        };
        let receipt = match spawn_source_process(
            launch, authority, boundary, deadline, &control, outputs, project,
        )
        .await
        {
            Ok(mut process) => {
                process.close_stdin();
                Ok(process
                    .wait(
                        control.cancelled(),
                        deadline.saturating_duration_since(Instant::now()),
                    )
                    .await)
            }
            Err(failure) => Err(failure),
        };
        let terminal = receipt
            .as_ref()
            .map(|receipt| receipt.terminal)
            .map_err(launch_outcome);
        let quiescence = tokio::task::spawn_blocking(move || match terminal {
            Ok(terminal) => settle_terminal(&terminal, prove_quiescent, |outcome| {
                source.defer_until_original_settled(outcome)
            }),
            Err(outcome) => {
                source.defer_until_original_settled(outcome)?;
                Ok(outcome)
            }
        })
        .await
        .unwrap_or(Err(Error::Protocol(
            "source Process settlement worker failed; inspect before retry",
        )));
        Ok(SourceProcessCompletion {
            receipt,
            quiescence,
        })
    });
    worker
        .await
        .map_err(|_| Error::Protocol("source Process owner failed; inspect before retry"))?
}

/// Consume a registered driver's prepared launch through the original
/// PipeProcess owner. The caller already owns durable effect intent and
/// must record the actual launch/terminal facts before releasing source
/// custody. The driver is responsible for real containment, not merely
/// choosing a working directory. This does not open held Agent admission.
pub async fn start_source_process<'a, P, A>(
    prepared: PreparedSandboxEffect<'a, PreparedPipeLaunch<P>, ProcessToolAuthority<A>>,
    deadline: Instant,
    cancellation: CancellationToken,
) -> Result<SourceProcessStart>
where
    P: Send + 'static,
    A: SandboxEffectAuthority + Send + 'static,
{
    start_fenced_source_process(prepared, deadline, cancellation, ordinary_projection).await
}

async fn start_fenced_source_process<P, A>(
    prepared: PreparedSandboxEffect<'_, PreparedPipeLaunch<P>, ProcessToolAuthority<A>>,
    deadline: Instant,
    cancellation: CancellationToken,
    project: impl FnOnce(SpawnOnce<'_>, (P, ProcessToolAuthority<A>), SandboxEffectLaunch)
        + Send
        + 'static,
) -> Result<SourceProcessStart>
where
    P: Send + 'static,
    A: SandboxEffectAuthority + Send + 'static,
{
    crate::source_authority::source_runtime()?;
    let tool = prepared.authority().tool.clone();
    let control = SourceProcessControl {
        tool: tool.clone(),
        cancellation,
        abandoned: None,
    };
    let (launch, authority, boundary, source) = prepared.admit_with_launch_authority()?;
    let mut launch = spawn_source_process(
        launch, authority, boundary, deadline, &control, None, project,
    )
    .await;
    let evidence = match &mut launch {
        Ok(process) => LaunchEvidence::Spawned(process.receipt_binding()),
        Err(failure) => LaunchEvidence::Failed(launch_outcome(failure)),
    };
    Ok(SourceProcessStart {
        launch,
        source: SourceProcessLease {
            source,
            tool,
            launch: evidence,
        },
    })
}

/// Opt-in provider-defined proof projection through the same original
/// source Process and factual settlement. No generic secret environment,
/// arbitrary target mapping or alternative source/tool admission.
pub async fn start_source_process_with_vault<'a, P, A, S>(
    prepared: PreparedSandboxEffect<'a, PreparedPipeLaunch<P>, ProcessToolAuthority<A>>,
    deadline: Instant,
    cancellation: CancellationToken,
    registry: aw_agent_core::VaultProviderRegistryReader,
    handle: aw_agent_core::VaultProviderHandle<aw_store::SigningVaultProvider<S>>,
    selection: aw_store::SigningProcessProof,
) -> Result<SourceProcessStart>
where
    P: Send + 'static,
    A: SandboxEffectAuthority + Send + 'static,
    S: aw_store::SecretStore + 'static,
{
    let prepared = prepared.with_vault_projection_claim(selection.projection_claim(
        &handle.descriptor().provider,
        aw_agent_core::VaultProjection::Env,
    )?)?;
    start_fenced_source_process(
        prepared,
        deadline,
        cancellation,
        signing_projection(
            registry,
            handle,
            selection,
            aw_agent_core::VaultProjection::Env,
        ),
    )
    .await
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::AuthenticatedToolGrantEvidence;
    use aw_agent_core::{
        AccountOwner, Agent, AgentOptions, BillingOwner, CheckpointPolicy, CredentialCustody,
        DriverKey, InvocationIdentity, JournalEntry, Message, ModelCall, ModelFuture, ModelOutput,
        NamedSourceAccess, PrincipalId, Provider, Role, SandboxDriverRegistry, SchemaSupport,
        SourceAccess, SourceBinding, SourceDriverRegistry, SourceDriverSchemas, SourceName,
        SourceSetLimit, ToolCall, ToolEffect, ToolOutput, ToolRecord, ToolSource,
        ToolSourceEvidence, ToolStatus, TurnJournal, TurnRecord as Turn, TurnStart,
    };
    use aw_store::{
        SandboxEffectOrigin, SandboxEffectPlan, SandboxEffectRequest, SandboxGrantPolicy,
        SandboxPolicyEvidence, SandboxSourceGrant, SessionBinding, SessionStore,
        SourceMutationOutcome, SourceMutationSet, VersionedSourceBinding,
    };
    use aw_tools_adapter::{LocalToolOptions, ToolMode};
    use rusqlite::{params, Connection};
    use std::{
        os::unix::fs::DirBuilderExt, path::PathBuf, process::Command, sync::Arc, time::Duration,
    };
    use tokio::sync::{OwnedRwLockReadGuard, RwLock};

    struct FixtureSource;

    impl aw_agent_core::SourceDriverCompatibility for FixtureSource {
        fn validate_retained(
            &self,
            artifact: aw_agent_core::RetainedSourceArtifact<'_>,
        ) -> aw_agent_core::Result<()> {
            match artifact {
                aw_agent_core::RetainedSourceArtifact::Binding(binding) => binding.validate(),
                _ => Err(aw_agent_core::Error::Denied(
                    "fixture supports bindings only",
                )),
            }
        }
    }

    struct Temp(PathBuf);
    impl Temp {
        fn new(prefix: &str) -> Self {
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path =
                std::env::temp_dir().join(format!("{prefix}-{}-{nonce}", std::process::id()));
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&path)
                .unwrap();
            Self(path)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    // The journal begins as ambient in these fixtures. Retrofit the same
    // exact source layout only in test setup, never via the publication API.
    fn attach_source_fixture(
        store: &SessionStore,
        actor: &PrincipalId,
        project: &str,
        layout: &SessionBinding,
        sources: &[SourceBinding],
        database: &std::path::Path,
        (session, branch): (&str, &str),
    ) -> aw_store::SandboxSnapshot {
        let isolated = SessionBinding {
            working_directory: layout.working_directory.join("fixture-isolated"),
            tool_root: layout.tool_root.join("fixture-isolated"),
            ..layout.clone()
        };
        let isolated = store
            .sandbox_create_fresh_with_sources(actor, project, &isolated, sources)
            .unwrap();
        let mut c = Connection::open(database).unwrap();
        let tx = c.transaction().unwrap();
        let sandbox: String = tx
            .query_row(
                "UPDATE agent_state_current SET admission='held'
                 WHERE session_id=?1 AND branch_id=?2 RETURNING sandbox_id",
                params![session, branch],
                |row| row.get(0),
            )
            .unwrap();
        tx.execute(
            "UPDATE sandbox_source_bindings_current SET sandbox_id=?1 WHERE sandbox_id=?2",
            params![sandbox, isolated.canonical_ref],
        )
        .unwrap();
        tx.commit().unwrap();
        store.sandbox_get(actor, &sandbox).unwrap()
    }

    struct NoInference;
    impl Provider for NoInference {
        fn invoke<'a>(&'a self, _: ModelCall<'a>, _: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            Box::pin(async { Err(Error::Denied("fixture cannot invoke a provider")) })
        }
    }

    struct HostGuard {
        _guard: OwnedRwLockReadGuard<()>,
        policy: SandboxGrantPolicy,
        tools: Vec<NamedSourceAccess>,
    }

    impl SandboxEffectAuthority for HostGuard {
        fn policy(&self) -> &SandboxGrantPolicy {
            &self.policy
        }
        fn tool_ceiling(&self) -> &[NamedSourceAccess] {
            &self.tools
        }
    }

    // Fixed trusted fixture commands, not a general shell containment
    // implementation. Real Process/launch custody is exercised below.
    struct FixtureDriver {
        bash: PathBuf,
    }

    struct LaunchPin(Arc<RwLock<()>>);
    impl Drop for LaunchPin {
        fn drop(&mut self) {
            assert!(
                self.0.try_write().is_err(),
                "host guard must outlive launch pins"
            );
        }
    }

    // A successful independent proof must remain held until the original
    // owner's commit. This fixture's fixed child has no descendants; its
    // actual reaped terminal plus host exclusion is sufficient for it only.
    struct HeldProof {
        _guard: OwnedRwLockReadGuard<()>,
        database: PathBuf,
        effect_id: String,
        fact: &'static str,
    }

    impl Drop for HeldProof {
        fn drop(&mut self) {
            let committed: bool = Connection::open(&self.database).unwrap().query_row(
                "SELECT EXISTS(SELECT 1 FROM commit_log WHERE entity_type='source_effect' AND entity_id=?1 AND kind=?2)",
                params![self.effect_id, self.fact], |row| row.get(0),
            ).unwrap();
            assert!(
                committed,
                "physical proof guard dropped before original fact committed"
            );
        }
    }

    fn fixture_command(id: &str) -> &'static str {
        if id.starts_with("host:broker-") {
            // Fixed reviewed builtin-only consumer. Two requests succeed;
            // after the fixture's independent revoke, the next gets EOF.
            r#"fd=$AW_VAULT_SIGNING_BROKER_FD
               printf S >&"$fd" && IFS= read -r -u "$fd" first && [[ $first =~ ^[0-9a-f]{64}$ ]] || exit 30
               printf S >&"$fd" && IFS= read -r -u "$fd" second && [[ $second == "$first" ]] || exit 31
               printf ready > broker-ready
               while [[ ! -f broker-resume ]]; do :; done
               printf S >&"$fd" || exit 32
               if IFS= read -r -u "$fd" refused; then exit 33; fi
               printf done"#
        } else if id.starts_with("host:vault-") {
            r#"[[ "$AW_VAULT_SIGNING_PROOF" =~ ^[0-9a-f]{64}$ ]] || exit 21; printf changed > code; printf done"#
        } else if id == "host:interrupted" {
            // Fixed single-child workload: shell builtins only. The marker
            // proves actual execution before the result awaiter disappears.
            r#"[[ "$AW_VAULT_SIGNING_PROOF" =~ ^[0-9a-f]{64}$ ]] || exit 21; printf entered > entered; while :; do :; done"#
        } else {
            "printf changed > code; printf done"
        }
    }

    impl FixtureDriver {
        fn prepare(
            &self,
            plan: &SandboxEffectPlan,
            lock: Arc<RwLock<()>>,
            id: &str,
        ) -> PreparedPipeLaunch<LaunchPin> {
            assert_eq!(plan.grant.sources.len(), 1);
            assert_eq!(plan.grant.sources[0].access, SourceAccess::ReadWrite);
            let mut command = Command::new(&self.bash);
            command
                .env_clear()
                .current_dir(&plan.sandbox.working_directory)
                .args(["--noprofile", "--norc", "-c", fixture_command(id)]);
            if id == "host:vault-collision" {
                command.env(aw_store::SIGNING_PROOF_ENV, "untrusted-reserved-value");
            }
            PreparedPipeLaunch::from_trusted_command(command, false, LaunchPin(lock))
        }
    }

    fn bash() -> PathBuf {
        std::env::var_os("AW_BASH")
            .map(PathBuf::from)
            .or_else(|| option_env!("AW_DEFAULT_BASH").map(PathBuf::from))
            .or_else(|| {
                ["/bin/bash", "/usr/bin/bash"]
                    .iter()
                    .map(PathBuf::from)
                    .find(|p| p.is_file())
            })
            .expect("real Process regression requires host-approved bash")
    }

    fn record(id: &str, status: ToolStatus, output: Option<ToolOutput>) -> ToolRecord {
        ToolRecord {
            authored: None,
            call: ToolCall {
                id: id.into(),
                name: "bash".into(),
                arguments: serde_json::json!({"command": fixture_command(id)}),
            },
            effect: ToolEffect::Process,
            execution_site: "local".into(),
            status,
            output,
        }
    }

    async fn finish_tool(
        journal: &impl TurnJournal,
        id: &str,
        status: ToolStatus,
        output: ToolOutput,
    ) -> ToolRecord {
        let record = record(id, status, Some(output));
        journal
            .append(
                1,
                JournalEntry::ToolFinished {
                    record: record.clone(),
                },
            )
            .await
            .unwrap();
        record
    }

    #[tokio::test]
    async fn source_process_handoff_uses_original_spawn_and_tool_authority() {
        let temp = Temp::new("aw-source-process");
        let source_root = temp.0.join("sources");
        std::fs::create_dir(&source_root).unwrap();
        let code = source_root.join("code");
        std::fs::write(&code, b"initial").unwrap();

        let actor = PrincipalId::new("internal:fixture:source-process").unwrap();
        let extensions = aw_agent_core::ExtensionRegistry::new();
        let schema = SchemaSupport::new(1, 1).unwrap();
        let (source, handle) = extensions
            .register("fixture", None, |r| {
                Ok((
                    r.source_driver(
                        "fixture-source",
                        SourceDriverSchemas {
                            binding: schema,
                            anchor: schema,
                            recovery: schema,
                        },
                        FixtureSource,
                    )?,
                    r.sandbox_driver("fixture-process", FixtureDriver { bash: bash() })?,
                ))
            })
            .unwrap();
        let driver_key = source.driver().clone();
        let drivers = extensions.source_drivers();
        let limit = SourceSetLimit::new(1).unwrap();
        let store = SessionStore::open_with_sources(&temp.0, drivers.clone(), limit).unwrap();
        let layout = SessionBinding {
            working_directory: source_root.clone(),
            tool_root: source_root.clone(),
            system_prompt: "fixture".into(),
            profile_hint: "fixture".into(),
            model_hint: "fixture".into(),
            destination_fingerprint: "0".repeat(64),
        };
        let (session, branch) = store
            .create(&actor, "source Process", layout.clone())
            .unwrap();
        let (reference, project, user, domain): (String, String, String, String) = {
            let connection = Connection::open(temp.0.join("sessions.sqlite3")).unwrap();
            connection.query_row(
                "SELECT '/d:'||domain_handle||'/i:'||identity_handle||'/p:'||project_handle||'/a:'||agent_handle,
                        '/d:'||domain_handle||'/i:'||identity_handle||'/p:'||project_handle,
                        owner_handle,domain_handle FROM agent_state_current
                 WHERE session_id=?1 AND branch_id=?2",
                params![session.id, branch.id],
                |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?)),
            ).unwrap()
        };
        let binding = SourceBinding {
            name: SourceName::new("code").unwrap(),
            driver: driver_key,
            binding_schema: 1,
            source_ref: "fixture:code".into(),
            materialization: code.to_str().unwrap().into(),
            access: SourceAccess::ReadWrite,
            checkpoint_policy: CheckpointPolicy::Required,
        };
        // Exercise the original journal owner with an admitted source-free
        // Turn, then install the held source association only in this fixture.
        // No production path bypasses held Agent admission.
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
        let (_, journal) = store.activate(&actor, &session.id, &branch.id).unwrap();
        journal
            .begin(
                TurnStart {
                    turn_id: 1,
                    prompt: "source effect fixture".into(),
                    identity: identity.clone(),
                }
                .into(),
            )
            .await
            .unwrap();
        let calls = [
            "host:stale",
            "host:stale-source",
            "host:cancelled",
            "host:closed-scope",
            "host:vault-stale",
            "host:vault-collision",
            "host:vault-mismatched-claim",
            "host:vault-downgrade",
            "host:vault-valid",
            #[cfg(target_os = "linux")]
            "host:broker-provider-revoke",
            #[cfg(target_os = "linux")]
            "host:broker-grant-revoke",
            "host:write",
            "host:unproven",
            "host:interrupted",
        ];
        let mut assistant = Message::text(1025, Role::Assistant, "");
        assistant.tool_calls = calls
            .iter()
            .map(|id| record(id, ToolStatus::Running, None).call)
            .collect();
        journal
            .append(1, JournalEntry::Assistant { message: assistant })
            .await
            .unwrap();
        for id in calls {
            journal
                .append(
                    1,
                    JournalEntry::ToolStarted {
                        record: record(id, ToolStatus::Running, None),
                        source: Some(ToolSourceEvidence::trusted_host()),
                    },
                )
                .await
                .unwrap();
        }
        let mut final_records = Vec::new();
        let sandbox = attach_source_fixture(
            &store,
            &actor,
            &project,
            &layout,
            std::slice::from_ref(&binding),
            &temp.0.join("sessions.sqlite3"),
            (&session.id, &branch.id),
        );
        let policy = SandboxGrantPolicy {
            agent_ref: reference.clone(),
            sandbox_ref: sandbox.canonical_ref.clone(),
            actor: actor.clone(),
            actor_user_id: user,
            evidence: SandboxPolicyEvidence {
                policy_ref: "host:fixture-policy".into(),
                policy_digest: [1; 32],
                authority_ref: "host:fixture-authority".into(),
                authority_generation: 1,
            },
            sources: vec![SandboxSourceGrant::from_binding(
                &VersionedSourceBinding {
                    binding: binding.clone(),
                    binding_rev: 1,
                },
                SourceAccess::ReadWrite,
            )],
        };
        store
            .sandbox_grant_set(&actor, &reference, 0, Some(&policy))
            .unwrap();
        let tools = vec![NamedSourceAccess {
            name: binding.name.clone(),
            access: SourceAccess::ReadWrite,
        }];
        let set = SourceMutationSet::from_bindings(&[binding]).unwrap();

        let mut options = LocalToolOptions::new(&source_root, ToolMode::Trusted);
        options.bash = Some(bash());
        options.selected_tools = vec!["bash".into()];
        let builder = Agent::builder().model(
            Arc::new(NoInference),
            AgentOptions::new("fixture", "fixture"),
        );
        let mut agent = crate::configure_local(builder, actor.clone(), &options)
            .unwrap()
            .build()
            .unwrap();
        let tool_authority = agent.tool_binding_authority();
        let capture = || {
            AuthenticatedToolGrantEvidence::capture(
                &tool_authority,
                &actor,
                "bash",
                "tools.bash",
                format!("d:{domain}"),
                &sandbox.canonical_ref,
                "host:source-process",
            )
            .unwrap()
        };

        let sandbox_drivers = extensions.sandbox_drivers();
        let reader = sandbox_drivers.reader().unwrap();
        let policy_lock = Arc::new(RwLock::new(()));
        let prepare = |effect_id: &str, evidence: AuthenticatedToolGrantEvidence| {
            store.sandbox_prepare_source_effect(
                SandboxEffectRequest {
                    actor: actor.clone(),
                    agent_ref: reference.clone(),
                    origin: SandboxEffectOrigin::Tool {
                        turn_id: 1,
                        call: record(effect_id, ToolStatus::Running, None).call,
                    },
                    sources: tools.clone(),
                },
                &reader,
                &handle,
                |_| {
                    let authority = ProcessToolAuthority::new(
                        HostGuard {
                            _guard: policy_lock.clone().try_read_owned().unwrap(),
                            policy: policy.clone(),
                            tools: tools.clone(),
                        },
                        tool_authority.clone(),
                        evidence,
                    )?;
                    let requirement = if effect_id == "host:closed-scope" {
                        aw_tools_adapter::process::ContainmentRequirement::ClosedDescendants
                    } else {
                        aw_tools_adapter::process::ContainmentRequirement::BestAvailable
                    };
                    Ok(authority
                        .requiring_process_containment(requirement)
                        .requiring_process_containment(
                            aw_tools_adapter::process::ContainmentRequirement::BestAvailable,
                        ))
                },
                |driver, plan, _| Ok(driver.prepare(plan, policy_lock.clone(), effect_id)),
            )
        };
        let deadline = || Instant::now() + Duration::from_secs(5);
        assert!(prepare("host:absent", capture()).is_err());

        // A stopped runtime drops the task without polling it. The same
        // original intent must still be unclaimed, not a source hazard.
        {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            let handle = runtime.handle().clone();
            runtime.shutdown_background();
            let _entered = handle.enter();
            let result = run_source_process(
                prepare("host:stale", capture()).unwrap(),
                deadline(),
                CancellationToken::new(),
                |_| -> Result<()> { panic!("discarded task cannot have a terminal") },
            )
            .await;
            assert!(matches!(result, Err(Error::Protocol(_))));
        }
        let stale = prepare("host:stale", capture()).unwrap();
        agent
            .revoke_registered_source_tool(&actor, "bash", &ToolSource::trusted_host())
            .unwrap();
        assert!(
            start_source_process(stale, deadline(), CancellationToken::new())
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&code).unwrap(), b"initial");
        assert!(policy_lock.try_write().is_ok());
        final_records.push(
            finish_tool(
                &journal,
                "host:stale",
                ToolStatus::Failed,
                ToolOutput::error("revoked before launch"),
            )
            .await,
        );
        store
            .acquire_source_mutation_barrier(&set, "host:after-stale")
            .unwrap()
            .settle(SourceMutationOutcome::Settled)
            .unwrap();
        agent
            .permit_registered_host_tool(actor.clone(), "bash")
            .unwrap();

        // Revoke and regrant *after* original admission, before the actual
        // spawn lane. The old decision must not follow the new generation.
        let stale_source = prepare("host:stale-source", capture()).unwrap();
        let control = SourceProcessControl {
            tool: stale_source.authority().tool.clone(),
            cancellation: CancellationToken::new(),
            abandoned: None,
        };
        let (launch, authority, boundary, source) =
            stale_source.admit_with_launch_authority().unwrap();
        let revoked = store
            .sandbox_grant_set(&actor, &reference, 1, None)
            .unwrap();
        store
            .sandbox_grant_set(&actor, &reference, revoked.revision, Some(&policy))
            .unwrap();
        let Err(failure) = spawn_source_process(
            launch,
            authority,
            boundary,
            deadline(),
            &control,
            None,
            ordinary_projection,
        )
        .await
        else {
            panic!("stale admitted source grant spawned a Process")
        };
        assert!(matches!(
            failure,
            PipeLaunchFailure::NotStarted(Error::Denied(_))
        ));
        assert_eq!(std::fs::read(&code).unwrap(), b"initial");
        final_records.push(
            finish_tool(
                &journal,
                "host:stale-source",
                ToolStatus::Failed,
                ToolOutput::error("source grant changed before spawn"),
            )
            .await,
        );
        source.settle(SandboxEffectOutcome::NotStarted).unwrap();

        let cancel = CancellationToken::new();
        cancel.cancel();
        for (id, cancellation) in [
            ("host:cancelled", cancel),
            ("host:closed-scope", CancellationToken::new()),
        ] {
            let prepared = prepare(id, capture()).unwrap();
            let (failure, direct) = if id == "host:cancelled" {
                let SourceProcessStart { launch, source } =
                    start_source_process(prepared, deadline(), cancellation)
                        .await
                        .unwrap();
                let Err(failure) = launch else {
                    panic!("cancelled Process spawned")
                };
                (failure, Some(source))
            } else {
                let completion =
                    run_source_process(prepared, deadline(), cancellation, |_| -> Result<()> {
                        panic!("no-spawn must not inspect a terminal")
                    })
                    .await
                    .unwrap();
                let Err(failure) = completion.receipt else {
                    panic!("denied Process spawned")
                };
                assert_eq!(
                    completion.quiescence.unwrap(),
                    SandboxEffectOutcome::NotStarted
                );
                (failure, None)
            };
            if id == "host:closed-scope" {
                assert!(matches!(
                    &failure,
                    PipeLaunchFailure::NotStarted(Error::Denied(
                        "required closed descendant containment is unavailable"
                    ))
                ));
            }
            assert!(matches!(failure, PipeLaunchFailure::NotStarted(_)));
            final_records.push(
                finish_tool(
                    &journal,
                    id,
                    ToolStatus::Failed,
                    ToolOutput::error("definite no-spawn"),
                )
                .await,
            );
            let outcome = match direct {
                Some(source) => source.settle_after_recorded_failure().unwrap(),
                None => store
                    .sandbox_settle_recorded_tool_source_effect(&actor, &reference, 1, id)
                    .unwrap()
                    .unwrap(),
            };
            assert_eq!(outcome, SandboxEffectOutcome::NotStarted);
        }
        assert_eq!(
            store
                .sandbox_get(&actor, &sandbox.canonical_ref)
                .unwrap()
                .rev,
            sandbox.rev
        );

        // An actual registered provider, using the original encrypted
        // SecretStore under a separate trusted root. Only its proof enters
        // the fixture's fixed child command; the raw key never leaves custody.
        let vault_root = temp.0.join("vault-provider");
        std::fs::create_dir(&vault_root).unwrap();
        let vault_key = DriverKey::builtin("fixture-signing").unwrap();
        let vault_registry = extensions.vault_providers();
        let vault_handle = aw_store::SigningVaultProvider::new(
            vault_key.clone(),
            aw_store::LocalSecretStore::open(&vault_root).unwrap(),
        )
        .unwrap()
        .register(&vault_registry)
        .unwrap();
        let provider = vault_registry.reader().unwrap().get(&vault_handle).unwrap();
        let target = aw_store::VaultGrantTarget {
            agent_ref: reference.clone(),
            actor: actor.clone(),
            name: SourceName::new("signing").unwrap(),
            entry: aw_agent_core::VaultEntryRef {
                provider: vault_key,
                entry: "fixture".into(),
            },
            projection: aw_agent_core::VaultProjection::Env,
            scope: "fixture-process".into(),
        };
        let attach = || {
            store
                .agent_vault_attach_signing(
                    &actor,
                    &reference,
                    &target.name,
                    store.agent_get(&actor, &reference).unwrap().rev,
                    &vault_registry.reader().unwrap(),
                    &vault_handle,
                    &target.entry.entry,
                )
                .unwrap()
        };
        provider
            .provision(&store, &actor, target.clone(), &[41; 32])
            .unwrap();
        let stale_rev = attach();
        let stale = prepare("host:vault-stale", capture()).unwrap();
        provider
            .provision(&store, &actor, target.clone(), &[73; 32])
            .unwrap();
        let current_rev = attach();
        let selection = |grant_rev| aw_store::SigningProcessProof {
            name: target.name.clone(),
            entry: target.entry.entry.clone(),
            scope: target.scope.clone(),
            grant_rev,
            challenge: b"fixture challenge".to_vec(),
        };
        let collision = prepare("host:vault-collision", capture()).unwrap();
        for (id, prepared, rev) in [
            ("host:vault-stale", stale, stale_rev),
            ("host:vault-collision", collision, current_rev),
        ] {
            let completion = run_source_process_with_vault(
                prepared,
                deadline(),
                CancellationToken::new(),
                vault_registry.reader().unwrap(),
                vault_handle.clone(),
                selection(rev),
                |_| -> Result<()> {
                    panic!("refused Vault projection must not inspect a terminal")
                },
            )
            .await
            .unwrap();
            let Err(failure) = completion.receipt else {
                panic!("refused Vault projection spawned a Process");
            };
            assert_eq!(
                completion.quiescence.unwrap(),
                SandboxEffectOutcome::NotStarted
            );
            assert!(matches!(
                failure,
                PipeLaunchFailure::NotStarted(Error::Denied(_))
            ));
            assert_eq!(std::fs::read(&code).unwrap(), b"initial");
            final_records.push(
                finish_tool(
                    &journal,
                    id,
                    ToolStatus::Failed,
                    ToolOutput::error("Vault launch refused"),
                )
                .await,
            );
            assert_eq!(
                store
                    .sandbox_settle_recorded_tool_source_effect(&actor, &reference, 1, id)
                    .unwrap(),
                Some(SandboxEffectOutcome::NotStarted)
            );
        }
        // The final launch must consume the exact immutable projection
        // selection. A different valid current grant or an ordinary launch
        // callback cannot reinterpret a previously sealed Process claim.
        for id in ["host:vault-mismatched-claim", "host:vault-downgrade"] {
            let selected_rev = if id == "host:vault-mismatched-claim" {
                stale_rev
            } else {
                current_rev
            };
            let prepared = prepare(id, capture())
                .unwrap()
                .with_vault_projection_claim(
                    selection(selected_rev)
                        .projection_claim(
                            &vault_handle.descriptor().provider,
                            aw_agent_core::VaultProjection::Env,
                        )
                        .unwrap(),
                )
                .unwrap();
            let completion = if id == "host:vault-downgrade" {
                run_source_process(
                    prepared,
                    deadline(),
                    CancellationToken::new(),
                    |_| -> Result<()> { panic!("refused projection downgrade must not spawn") },
                )
                .await
                .unwrap()
            } else {
                run_fenced_source_process(
                    prepared,
                    deadline(),
                    CancellationToken::new(),
                    None,
                    signing_projection(
                        vault_registry.reader().unwrap(),
                        vault_handle.clone(),
                        selection(current_rev),
                        aw_agent_core::VaultProjection::Env,
                    ),
                    |_| -> Result<()> { panic!("mismatched Vault claim must not spawn") },
                )
                .await
                .unwrap()
            };
            assert!(matches!(
                completion.receipt,
                Err(PipeLaunchFailure::NotStarted(_))
            ));
            assert_eq!(
                completion.quiescence.unwrap(),
                SandboxEffectOutcome::NotStarted
            );
            assert_eq!(std::fs::read(&code).unwrap(), b"initial");
            final_records.push(
                finish_tool(
                    &journal,
                    id,
                    ToolStatus::Failed,
                    ToolOutput::error("original Vault projection claim refused"),
                )
                .await,
            );
            assert_eq!(
                store
                    .sandbox_settle_recorded_tool_source_effect(&actor, &reference, 1, id)
                    .unwrap(),
                Some(SandboxEffectOutcome::NotStarted)
            );
        }
        let valid = prepare("host:vault-valid", capture()).unwrap();
        let valid_id = valid.plan().effect_id.clone();
        let SourceProcessStart { launch, source } = start_source_process_with_vault(
            valid,
            deadline(),
            CancellationToken::new(),
            vault_registry.reader().unwrap(),
            vault_handle.clone(),
            selection(current_rev),
        )
        .await
        .unwrap();
        let receipt = launch
            .unwrap()
            .wait(source.wait_until_not_live(), Duration::from_secs(5))
            .await;
        assert_eq!(receipt.terminal.exit, ProcessExit::Code(0));
        assert_eq!(receipt.output.stdout.head, b"done");
        assert_eq!(std::fs::read(&code).unwrap(), b"changed");
        {
            // Exact actual source and Vault provenance in one original
            // committed claim, with one shared stable actor ceiling.
            let c = Connection::open(temp.0.join("sessions.sqlite3")).unwrap();
            let payload: String = c.query_row(
                "SELECT payload_json FROM commit_log WHERE entity_type='source_effect' AND entity_id=?1 AND kind='source.effect.claimed'",
                [&valid_id], |row| row.get(0),
            ).unwrap();
            let fact: serde_json::Value = serde_json::from_str(&payload).unwrap();
            let manifest = fact["fact"]["disclosure_manifest"].as_str().unwrap();
            assert_eq!(fact["fact"]["vault_projection"]["projection"], "env");
            assert_eq!(
                fact["fact"]["vault_projection"]["selection_digest"]
                    .as_array()
                    .unwrap()
                    .len(),
                32
            );
            assert!(!payload.contains("fixture challenge"));
            let entries: (usize, usize, usize) = c
                .query_row(
                    "SELECT sum(entry_kind='fact' AND entry_ref GLOB 'source-claim:*'),
                        sum(entry_kind='fact' AND entry_ref GLOB 'vault-claim:*'),
                        sum(entry_kind='authority_root')
                 FROM disclosure_manifest_entries WHERE node_digest=?1",
                    [manifest],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .unwrap();
            assert_eq!(entries, (1, 1, 1));
        }
        final_records.push(
            finish_tool(
                &journal,
                "host:vault-valid",
                ToolStatus::Succeeded,
                ToolOutput::text("done"),
            )
            .await,
        );
        assert_eq!(
            source
                .settle_after_recorded_terminal(&receipt, |_| Ok(HeldProof {
                    _guard: policy_lock.clone().try_read_owned().unwrap(),
                    database: temp.0.join("sessions.sqlite3"),
                    effect_id: valid_id,
                    fact: "source.effect.released",
                }))
                .unwrap(),
            SandboxEffectOutcome::Settled
        );
        let foreign_receipt = receipt;
        #[cfg(target_os = "linux")]
        let broker_revisions = {
            use aw_agent_core::VaultProjection;
            let mut broker_target = target.clone();
            broker_target.name = SourceName::new("broker").unwrap();
            broker_target.entry.entry = "broker".into();
            broker_target.projection = VaultProjection::Broker;
            for id in ["host:broker-provider-revoke", "host:broker-grant-revoke"] {
                for name in ["broker-ready", "broker-resume"] {
                    let path = source_root.join(name);
                    if path.exists() {
                        std::fs::remove_file(path).unwrap();
                    }
                }
                provider
                    .provision(&store, &actor, broker_target.clone(), &[59; 32])
                    .unwrap();
                let rev = store
                    .agent_vault_attach_signing(
                        &actor,
                        &reference,
                        &broker_target.name,
                        store.agent_get(&actor, &reference).unwrap().rev,
                        &vault_registry.reader().unwrap(),
                        &vault_handle,
                        &broker_target.entry.entry,
                    )
                    .unwrap();
                let selection = aw_store::SigningProcessProof {
                    name: broker_target.name.clone(),
                    entry: broker_target.entry.entry.clone(),
                    scope: broker_target.scope.clone(),
                    grant_rev: rev,
                    challenge: b"reviewed live broker challenge".to_vec(),
                };
                let prepared = prepare(id, capture())
                    .unwrap()
                    .with_vault_projection_claim(
                        selection
                            .projection_claim(
                                &vault_handle.descriptor().provider,
                                VaultProjection::Broker,
                            )
                            .unwrap(),
                    )
                    .unwrap();
                let effect_id = prepared.plan().effect_id.clone();
                let run = run_fenced_source_process(
                    prepared,
                    deadline(),
                    CancellationToken::new(),
                    None,
                    broker_projection(vault_registry.clone(), vault_handle.clone(), selection),
                    {
                        let policy_lock = policy_lock.clone();
                        let database = temp.0.join("sessions.sqlite3");
                        let effect_id = effect_id.clone();
                        move |terminal| {
                            assert_eq!(terminal.exit, ProcessExit::Code(0));
                            Ok(HeldProof {
                                _guard: policy_lock.try_read_owned().unwrap(),
                                database,
                                effect_id,
                                fact: "source.effect.quiescent",
                            })
                        }
                    },
                );
                let revoke = async {
                    tokio::time::timeout(Duration::from_secs(4), async {
                        while !source_root.join("broker-ready").exists() {
                            tokio::time::sleep(Duration::from_millis(5)).await;
                        }
                    })
                    .await
                    .expect("actual child must consume both live broker replies");
                    assert!(
                        policy_lock.try_write().is_err(),
                        "original launch pins and policy remain held"
                    );
                    let metadata = || {
                        store
                            .agent_vault_list_signing_metadata(
                                &actor,
                                &reference,
                                &vault_registry.reader().unwrap(),
                                &vault_handle,
                                |_, _| Ok(()),
                            )
                            .unwrap()
                    };
                    let rows = metadata();
                    let row = rows
                        .iter()
                        .find(|row| row.summary.name == broker_target.name)
                        .unwrap();
                    assert_eq!(row.summary.projection, VaultProjection::Broker);
                    assert!(row.entry.is_none());
                    let encoded = serde_json::to_value(row).unwrap();
                    assert!(encoded.get("entry").is_none());
                    assert!(encoded.get("scope").is_none());
                    assert!(encoded.get("challenge").is_none());
                    if id == "host:broker-provider-revoke" {
                        provider.revoke(&broker_target.entry.entry).unwrap();
                        let rows = metadata();
                        let row = rows
                            .iter()
                            .find(|row| row.summary.name == broker_target.name)
                            .unwrap();
                        assert!(row.entry.is_none());
                    } else {
                        // Replace the grant, not the provider. Neither the
                        // existing child nor a repeated withdrawal may act
                        // on the new generation of the same binding.
                        let epoch = store
                            .workspace_writer(&actor, None, &session.workspace_id)
                            .unwrap()
                            .writer_epoch;
                        let removal = aw_store::VaultSetRequest {
                            reference: ".".into(),
                            name: broker_target.name.clone(),
                            binding: None,
                            rev: store.agent_get(&actor, &reference).unwrap().rev,
                        };
                        let withdraw = || {
                            store
                                .agent_vault_maintain_host(&actor, &reference, &removal, id, epoch)
                                .unwrap()
                        };
                        let removed = withdraw();
                        assert_eq!(
                            removed,
                            aw_store::VaultSetOutcome::Applied {
                                rev: removal.rev + 1
                            }
                        );
                        assert!(metadata()
                            .iter()
                            .all(|row| row.summary.name != broker_target.name));
                        let replacement = store
                            .agent_vault_attach_signing(
                                &actor,
                                &reference,
                                &broker_target.name,
                                removal.rev + 1,
                                &vault_registry.reader().unwrap(),
                                &vault_handle,
                                &broker_target.entry.entry,
                            )
                            .unwrap();
                        assert!(replacement > rev);
                        assert_eq!(withdraw(), removed);
                        assert!(metadata().iter().any(|row| {
                            row.summary.name == broker_target.name
                                && row.summary.grant_rev == replacement
                        }));
                    }
                    std::fs::write(source_root.join("broker-resume"), b"resume").unwrap();
                };
                let (completion, ()) = tokio::join!(run, revoke);
                let completion = completion.unwrap();
                let receipt = completion.receipt.unwrap();
                assert_eq!(
                    receipt.terminal.exit,
                    ProcessExit::Code(0),
                    "{:?}",
                    receipt.output.stderr
                );
                assert_eq!(receipt.output.stdout.head, b"done");
                assert_eq!(
                    completion.quiescence.unwrap(),
                    SandboxEffectOutcome::Settled
                );
                assert!(
                    policy_lock.try_write().is_ok(),
                    "broker retired before source proof completion"
                );
                final_records.push(
                    finish_tool(
                        &journal,
                        id,
                        ToolStatus::Succeeded,
                        ToolOutput::text("done"),
                    )
                    .await,
                );
                assert_eq!(
                    store
                        .sandbox_settle_recorded_tool_source_effect(&actor, &reference, 1, id)
                        .unwrap(),
                    Some(SandboxEffectOutcome::Settled)
                );
            }
            2
        };
        #[cfg(not(target_os = "linux"))]
        let broker_revisions = 0;
        let prepared = prepare("host:write", capture()).unwrap();
        let effect_id = prepared.plan().effect_id.clone();
        assert!(store
            .acquire_source_mutation_barrier(&set, &effect_id)
            .is_err());
        let duplicate = prepare("host:write", capture()).unwrap();
        let SourceProcessStart { launch, source } =
            start_source_process(prepared, deadline(), CancellationToken::new())
                .await
                .unwrap();
        let process = launch.unwrap();
        assert!(
            start_source_process(duplicate, deadline(), CancellationToken::new())
                .await
                .is_err()
        );
        assert!(policy_lock.try_write().is_ok());
        assert!(store
            .acquire_source_mutation_barrier(&set, "host:running")
            .is_err());
        let receipt = process
            .wait(source.wait_until_not_live(), Duration::from_secs(5))
            .await;
        assert_eq!(receipt.terminal.exit, ProcessExit::Code(0));
        assert_eq!(receipt.output.stdout.head, b"done");
        assert_eq!(std::fs::read(&code).unwrap(), b"changed");
        assert!(store
            .acquire_source_mutation_barrier(&set, "host:unsettled")
            .is_err());
        agent
            .revoke_registered_source_tool(&actor, "bash", &ToolSource::trusted_host())
            .unwrap();
        source.wait_until_not_live().await;
        final_records.push(
            finish_tool(
                &journal,
                "host:write",
                ToolStatus::Succeeded,
                ToolOutput::text("done"),
            )
            .await,
        );
        let agent_before = store.agent_get(&actor, &reference).unwrap();
        // Even a successful receipt from a prior real Process cannot be
        // attached to this lease; keep original source custody unknown.
        assert!(source
            .settle_after_recorded_terminal(&foreign_receipt, |_| -> Result<()> {
                panic!("foreign Process receipt must not enter proof")
            })
            .is_err());
        assert_eq!(
            store
                .sandbox_get(&actor, &sandbox.canonical_ref)
                .unwrap()
                .rev,
            sandbox.rev + 1 + broker_revisions
        );
        assert!(store
            .acquire_source_mutation_barrier(&set, "host:foreign-receipt")
            .is_err());
        let recovery_target = |call_id| SourceToolRecoveryTarget {
            agent_ref: &reference,
            turn_id: 1,
            call_id,
        };
        let unavailable = SandboxDriverRegistry::new();
        assert!(recover_source_process(
            &store,
            &actor,
            recovery_target("host:write"),
            &sandbox.canonical_ref,
            &unavailable,
            &handle,
            |_, _| -> Result<()> {
                panic!("unregistered recovery implementation must not inspect")
            }
        )
        .is_err());
        // Original actual fixed child contains only shell builtins. Its
        // real terminal and independent driver fence (not a group scan)
        // prove permanent fixture quiescence.
        assert_eq!(
            recover_source_process(
                &store,
                &actor,
                recovery_target("host:write"),
                &sandbox.canonical_ref,
                &sandbox_drivers,
                &handle,
                |driver, recovery| {
                    assert_eq!(driver.bash, bash());
                    assert_eq!(recovery.effect_id, effect_id);
                    assert_eq!(
                        recovery.original.call,
                        record("host:write", ToolStatus::Running, None).call
                    );
                    assert_eq!(receipt.terminal.exit, ProcessExit::Code(0));
                    Ok(HeldProof {
                        _guard: policy_lock.clone().try_read_owned().unwrap(),
                        database: temp.0.join("sessions.sqlite3"),
                        effect_id: recovery.effect_id.clone(),
                        fact: "source.effect.released",
                    })
                }
            )
            .unwrap(),
            SandboxEffectOutcome::Settled
        );
        assert_eq!(
            store
                .sandbox_get(&actor, &sandbox.canonical_ref)
                .unwrap()
                .rev,
            sandbox.rev + 2 + broker_revisions
        );
        assert_eq!(store.agent_get(&actor, &reference).unwrap(), agent_before);
        assert_eq!(
            recover_source_process(
                &store,
                &actor,
                recovery_target("host:write"),
                &sandbox.canonical_ref,
                &unavailable,
                &handle,
                |_, _| -> Result<()> {
                    panic!("released custody must not acquire a driver or inspect")
                }
            )
            .unwrap(),
            SandboxEffectOutcome::Settled
        );
        // The exact selector is applied before replay, even for the same
        // original driver and Sandbox. Do not disclose a different effect.
        assert!(store
            .sandbox_recover_tool_source_effect_exact(
                &actor,
                &reference,
                1,
                "host:write",
                SandboxToolRecoverySelection {
                    driver: &handle.descriptor().driver,
                    sandbox_ref: Some(&sandbox.canonical_ref),
                    effects: &[ToolEffect::Write],
                    source: &ToolSource::trusted_host(),
                    execution_site: Some("local"),
                },
                |_| panic!("wrong effect kind cannot replay Process release")
            )
            .is_err());
        assert!(store.activate(&actor, &session.id, &branch.id).is_err());

        agent
            .permit_registered_host_tool(actor.clone(), "bash")
            .unwrap();
        let prepared = prepare("host:unproven", capture()).unwrap();
        let unresolved_id = prepared.plan().effect_id.clone();
        let completion = run_source_process(
            prepared,
            deadline(),
            CancellationToken::new(),
            |_| -> Result<()> {
                Err(Error::Conflict(
                    "fixture cannot prove source quiescence yet",
                ))
            },
        )
        .await
        .unwrap();
        // Physical process truth survives failure to prove source quiescence.
        let receipt = completion.receipt.unwrap();
        assert_eq!(receipt.terminal.exit, ProcessExit::Code(0));
        assert_eq!(receipt.output.stdout.head, b"done");
        assert!(completion.quiescence.is_err());
        assert!(store
            .acquire_source_mutation_barrier(&set, "host:unknown")
            .is_err());
        assert!(store
            .sandbox_recover_tool_source_effect(&actor, &reference, 1, "host:unproven", |_| panic!(
                "missing original terminal cannot release or inspect"
            ))
            .is_err());
        assert!(prepare("host:unproven", capture()).is_err());
        final_records.push(
            finish_tool(
                &journal,
                "host:unproven",
                ToolStatus::Succeeded,
                ToolOutput::text("done"),
            )
            .await,
        );

        // A durable logical receipt and a real direct Unix terminal alone
        // still cannot prove descendant quiescence.
        assert_eq!(
            receipt.terminal.occupancy,
            aw_tools::filesystem::runner::Occupancy::Unknown
        );
        assert!(recover_source_process(
            &store,
            &actor,
            recovery_target("host:unproven"),
            &sandbox.canonical_ref,
            &sandbox_drivers,
            &handle,
            |_, recovery| -> Result<()> {
                assert_eq!(recovery.effect_id, unresolved_id);
                assert_eq!(recovery.original.call, recovery.terminal.call);
                Err(Error::Conflict(
                    "fixture cannot prove source quiescence yet",
                ))
            }
        )
        .is_err());
        assert!(store
            .acquire_source_mutation_barrier(&set, "host:still-unproven")
            .is_err());
        // Existing ToolFinished recovery still works and retains its
        // original numeric release receipt. This exact fixed child has
        // no descendants; its known terminal proves fixture quiescence.
        assert_eq!(
            recover_source_process(
                &store,
                &actor,
                recovery_target("host:unproven"),
                &sandbox.canonical_ref,
                &sandbox_drivers,
                &handle,
                |_, recovery| {
                    assert_eq!(recovery.effect_id, unresolved_id);
                    assert!(matches!(
                        recovery.terminal_ref,
                        aw_store::SandboxToolTerminalRef::ToolFinished(_)
                    ));
                    assert_eq!(recovery.terminal.status, ToolStatus::Succeeded);
                    Ok(HeldProof {
                        _guard: policy_lock.clone().try_read_owned().unwrap(),
                        database: temp.0.join("sessions.sqlite3"),
                        effect_id: recovery.effect_id.clone(),
                        fact: "source.effect.released",
                    })
                }
            )
            .unwrap(),
            SandboxEffectOutcome::Settled
        );

        // Loss of the awaiter while the real finite Vault Process is
        // running. The child first proves it received the projection.
        // Its original owner waits/reaps and records physical proof
        // independently of the lost result and provider withdrawal.
        let prepared = prepare("host:interrupted", capture()).unwrap();
        let interrupted_id = prepared.plan().effect_id.clone();
        let parent_cancel = CancellationToken::new();
        let mut pending = Box::pin(run_source_process_with_vault(
            prepared,
            deadline(),
            parent_cancel.clone(),
            vault_registry.reader().unwrap(),
            vault_handle.clone(),
            selection(current_rev),
            {
                let policy_lock = policy_lock.clone();
                let database = temp.0.join("sessions.sqlite3");
                let effect_id = interrupted_id.clone();
                move |terminal| {
                    // The trusted fixture command contains no child creation.
                    assert_eq!(
                        terminal.stop_reason(),
                        Some(aw_tools::execution_stop::StopReason::Cancelled)
                    );
                    Ok(HeldProof {
                        _guard: policy_lock.try_read_owned().unwrap(),
                        database,
                        effect_id,
                        fact: "source.effect.quiescent",
                    })
                }
            },
        ));
        let entered = source_root.join("entered");
        tokio::select! {
            _ = &mut pending => panic!("finite Process returned before result loss"),
            ready = tokio::time::timeout(Duration::from_secs(3), async {
                while !entered.exists() {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }) => ready.unwrap(),
        }
        // Withdrawal is future-only. It does not retroactively erase
        // the materialized proof or certify the already-running child.
        provider.revoke(&target.entry.entry).unwrap();
        assert!(store
            .acquire_source_mutation_barrier(&set, "host:vault-running")
            .is_err());
        drop(pending);
        assert!(!parent_cancel.is_cancelled());
        // Wait for the worker's original durable physical fact, not a
        // guessed delay or new process observation. Its Store owner
        // must stay live until this proof commits.
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let done: bool = Connection::open(temp.0.join("sessions.sqlite3"))
                    .unwrap()
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM commit_log
                         WHERE entity_type='source_effect' AND entity_id=?1 AND kind='source.effect.quiescent')",
                        [&interrupted_id],
                        |row| row.get(0),
                    )
                    .unwrap();
                if done {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert!(store
            .sandbox_recover_tool_source_effect(
                &actor,
                &reference,
                1,
                "host:interrupted",
                |_| panic!("a live unfinished Run is not an interrupted terminal")
            )
            .is_err());
        drop(journal);
        drop(store);

        let reopened = SessionStore::open(&temp.0).unwrap();
        assert!(reopened
            .acquire_source_mutation_barrier(&set, "host:restart")
            .is_err());
        assert!(reopened
            .sandbox_recover_tool_source_effect(
                &actor,
                &reference,
                1,
                "host:interrupted",
                |_| panic!("missing SourceDriver cannot inspect")
            )
            .is_err());
        drop(reopened);
        let reopened = SessionStore::open_with_sources(&temp.0, drivers, limit).unwrap();
        assert_eq!(
            reopened
                .sandbox_get(&actor, &sandbox.canonical_ref)
                .unwrap()
                .rev,
            sandbox.rev + 3 + broker_revisions
        );
        // Source claims stay fenced until the original Run closure is
        // paired with the worker's recorded physical fact.
        assert!(reopened
            .acquire_source_mutation_barrier(&set, "host:unknown-after-restart")
            .is_err());
        let history = || -> (String, String, u64, String) {
            let c = Connection::open(temp.0.join("sessions.sqlite3")).unwrap();
            c.query_row(
                "SELECT r.status,n.payload,(SELECT count(*) FROM run_events WHERE run_id=r.id),
                   (SELECT state FROM hazards WHERE run_id=r.id)
                 FROM runs r JOIN nodes n ON n.id=r.final_node WHERE r.session_id=?1 AND r.turn_id=1",
                [&session.id], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?))
            ).unwrap()
        };
        let original_history = history();
        assert_eq!(original_history.0, "interrupted");
        assert_eq!(original_history.3, "needs_inspection");
        final_records.push(record("host:interrupted", ToolStatus::Interrupted, None));
        let original_turn: Turn = serde_json::from_str(&original_history.1).unwrap();
        assert_eq!(
            serde_json::to_value(&original_turn.tool_records).unwrap(),
            serde_json::to_value(&final_records).unwrap()
        );
        assert_eq!(
            recover_source_process(
                &reopened,
                &actor,
                recovery_target("host:interrupted"),
                &sandbox.canonical_ref,
                &unavailable,
                &handle,
                |_, _| -> Result<()> {
                    panic!("recorded Process quiescence needs no driver or reinspection")
                }
            )
            .unwrap(),
            SandboxEffectOutcome::Settled
        );
        assert_eq!(
            recover_source_process(
                &reopened,
                &actor,
                recovery_target("host:interrupted"),
                &sandbox.canonical_ref,
                &unavailable,
                &handle,
                |_, _| -> Result<()> { panic!("released custody cannot replay inspection") }
            )
            .unwrap(),
            SandboxEffectOutcome::Settled
        );
        assert_eq!(
            reopened
                .sandbox_get(&actor, &sandbox.canonical_ref)
                .unwrap()
                .rev,
            sandbox.rev + 4 + broker_revisions
        );
        // No rewritten history, new tool receipt or blanket Run-hazard
        // acknowledgement from physical source settlement.
        assert_eq!(history(), original_history);
        reopened
            .acquire_source_mutation_barrier(&set, "host:after-recovery")
            .unwrap()
            .settle(SourceMutationOutcome::Settled)
            .unwrap();
        assert!(reopened.activate(&actor, &session.id, &branch.id).is_err());
        drop(reopened);
        // Terminal replay is lookup-only even on a later degraded owner
        // reopen. The broader unresolved Run still gates future effects.
        let reopened = SessionStore::open(&temp.0).unwrap();
        for id in ["host:unproven", "host:interrupted"] {
            assert_eq!(
                reopened
                    .sandbox_recover_tool_source_effect(&actor, &reference, 1, id, |_| panic!(
                        "terminal replay requires no provider or inspection"
                    ))
                    .unwrap(),
                SandboxEffectOutcome::Settled
            );
        }
        assert_eq!(history(), original_history);
        assert_eq!(
            reopened
                .sandbox_get(&actor, &sandbox.canonical_ref)
                .unwrap()
                .rev,
            sandbox.rev + 4 + broker_revisions
        );
        assert!(reopened.activate(&actor, &session.id, &branch.id).is_err());

        // The independent release above had no worker fact. A conflicting
        // fact must invalidate lookup, not trigger a second inspection.
        let db = Connection::open(temp.0.join("sessions.sqlite3")).unwrap();
        db.execute(
            "INSERT INTO commit_log(event_id,store_id,tx_id,kind,entity_type,entity_id,
                                    actor,schema_version,payload_json,created_at)
             SELECT 'late-worker',store_id,'late-worker','source.effect.quiescent',
                    entity_type,entity_id,actor,schema_version,
                    json_object('sync_scope','local','fact','not_started'),created_at
             FROM commit_log WHERE entity_id=?1 AND kind='source.effect.released'",
            [&unresolved_id],
        )
        .unwrap();
        assert!(matches!(
            reopened.sandbox_recover_tool_source_effect(
                &actor,
                &reference,
                1,
                "host:unproven",
                |_| panic!("contradictory custody must not be retried")
            ),
            Err(Error::Storage(_))
        ));
    }

    // Original route receives an existing Tool. The source-aware route must
    // never invoke an ambient-root fallback, including on a denied path.
    struct NoFallback;
    impl aw_agent_core::Tool for NoFallback {
        fn spec(&self) -> aw_agent_core::ToolSpec {
            panic!("unexpected ambient tool")
        }
        fn validate(&self, _: &serde_json::Value) -> Result<()> {
            panic!("unexpected ambient validation")
        }
        fn execute<'a>(
            &'a self,
            _: aw_agent_core::ToolContext,
            _: &'a serde_json::Value,
        ) -> aw_agent_core::ToolFuture<'a> {
            panic!("unexpected ambient execution")
        }
    }

    #[tokio::test]
    async fn native_source_route_uses_pinned_capability_and_original_receipt() {
        use crate::source_approval::NativeSourceApprovalSpec;
        #[cfg(not(feature = "git-source-effects"))]
        use crate::source_approval::{NativeSourceApproval, NativeSourceDirectorySpec};
        #[cfg(not(feature = "git-source-effects"))]
        use crate::source_filesystem::{ApprovedSourceLayout, NativeSourceAdmission};
        use crate::source_filesystem::{NativeFilesystemDriver, SourceFilesystemRoute};
        #[cfg(feature = "git-source-effects")]
        use crate::source_git::{
            GitNativeSourceHost, GitNativeSourceResolver, GitSourceApprovalDirectory,
            NativeSourceRecoveryTarget,
        };
        use aw_agent_core::{
            AgentExecutionBinding, Hook, HookContext, HookEvent, InvocationScope, ToolContext,
        };
        use aw_tools::{
            filesystem::{backend::SecuredFilesystem, schema::Tool as FsTool},
            OperationId,
        };
        use aw_tools_adapter::{
            native_filesystem::{reopen_source_artifacts, CapabilitySet, GrantSpec, PreparedGrant},
            operation_router::OperationRouter,
        };

        // Observe the original claim while an existing filesystem
        // mutation lock prevents the worker from completing.
        async fn wait_claim(database: &std::path::Path, call_id: &str) {
            tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    let claimed: bool = Connection::open(database)
                        .unwrap()
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM commit_log l JOIN run_events e
                         ON l.entity_id='source-tool:'||e.seq
                         WHERE l.entity_type='source_effect' AND l.kind='source.effect.claimed'
                           AND json_extract(e.payload,'$.record.call.id')=?1)",
                            [call_id],
                            |row| row.get(0),
                        )
                        .unwrap();
                    if claimed {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
        }
        let temp = Temp::new("aw-source-native");
        let base = temp.0.join("source");
        std::fs::create_dir_all(base.join("code")).unwrap();
        let base = base.canonicalize().unwrap();
        let root = base.join("code");
        let data = base.join("data");
        std::fs::create_dir(&data).unwrap();
        std::fs::write(root.join("code"), "initial").unwrap();
        std::fs::write(data.join("code"), "read-only data").unwrap();
        std::fs::create_dir(base.join("unapproved")).unwrap();
        std::fs::write(base.join("unapproved/code"), "unapproved secret").unwrap();
        let outside = temp.0.join("outside");
        std::fs::write(&outside, "protected").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("escape")).unwrap();
        let actor = PrincipalId::new("internal:fixture:native-source").unwrap();
        let registry = SourceDriverRegistry::new();
        #[cfg(not(feature = "git-source-effects"))]
        let bindings = {
            let source_driver = DriverKey::builtin("fixture-source").unwrap();
            let schema = SchemaSupport::new(1, 1).unwrap();
            registry
                .register(
                    source_driver.clone(),
                    SourceDriverSchemas {
                        binding: schema,
                        anchor: schema,
                        recovery: schema,
                    },
                    FixtureSource,
                )
                .unwrap();
            [("code", &root), ("data", &data)].map(|(name, path)| SourceBinding {
                name: SourceName::new(name).unwrap(),
                driver: source_driver.clone(),
                binding_schema: 1,
                source_ref: format!("fixture:directory:{name}"),
                materialization: path.to_str().unwrap().into(),
                access: SourceAccess::ReadWrite,
                checkpoint_policy: CheckpointPolicy::Required,
            })
        };
        #[cfg(feature = "git-source-effects")]
        let (git_handle, bindings) = {
            let git = std::env::var_os("AW_GIT")
                .map(PathBuf::from)
                .or_else(|| option_env!("AW_DEFAULT_GIT").map(PathBuf::from))
                .unwrap_or_else(|| PathBuf::from("/usr/bin/git"));
            for directory in [&root, &data] {
                for args in [
                    &["init", "--initial-branch=main"][..],
                    &["add", "code"][..],
                    &[
                        "-c",
                        "user.name=Fixture",
                        "-c",
                        "user.email=fixture@example.invalid",
                        "-c",
                        "core.hooksPath=/dev/null",
                        "commit",
                        "--no-gpg-sign",
                        "-m",
                        "fixture",
                    ][..],
                ] {
                    let output = Command::new(&git)
                        .current_dir(directory)
                        .env("GIT_CONFIG_NOSYSTEM", "1")
                        .env("GIT_CONFIG_GLOBAL", "/dev/null")
                        .args(args)
                        .output()
                        .unwrap();
                    assert!(
                        output.status.success(),
                        "fixture Git: {}",
                        String::from_utf8_lossy(&output.stderr)
                    );
                }
            }
            let handle = aw_git::source_driver::GitSourceDriver::new(git)
                .unwrap()
                .register(&registry)
                .unwrap();
            let driver = registry.reader().unwrap().get(&handle).unwrap();
            let bindings = [("code", &root), ("data", &data)].map(|(name, path)| {
                driver
                    .binding(
                        path,
                        SourceName::new(name).unwrap(),
                        SourceAccess::ReadWrite,
                        CheckpointPolicy::Required,
                    )
                    .unwrap()
            });
            (handle, bindings)
        };
        let limit = SourceSetLimit::new(2).unwrap();
        let store = SessionStore::open_with_sources(&temp.0, registry.clone(), limit).unwrap();
        let layout = SessionBinding {
            working_directory: base.clone(),
            tool_root: base.clone(),
            system_prompt: "fixture".into(),
            profile_hint: "fixture".into(),
            model_hint: "fixture".into(),
            destination_fingerprint: "0".repeat(64),
        };
        let (session, branch) = store
            .create(&actor, "native source", layout.clone())
            .unwrap();
        let (reference, project): (String, String) = {
            let c = Connection::open(temp.0.join("sessions.sqlite3")).unwrap();
            c.query_row(
                "SELECT '/d:'||domain_handle||'/i:'||identity_handle||'/p:'||project_handle||'/a:'||agent_handle,
                        '/d:'||domain_handle||'/i:'||identity_handle||'/p:'||project_handle
                 FROM agent_state_current WHERE session_id=?1 AND branch_id=?2",
                params![session.id,branch.id], |row| Ok((row.get(0)?,row.get(1)?)),
            ).unwrap()
        };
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
        let (_, journal) = store.activate(&actor, &session.id, &branch.id).unwrap();
        journal
            .begin(
                TurnStart {
                    turn_id: 1,
                    prompt: "native source fixture".into(),
                    identity: identity.clone(),
                }
                .into(),
            )
            .await
            .unwrap();
        let mut records = vec![
            (
                "native:read",
                FsTool::Read,
                ToolEffect::Read,
                serde_json::json!({"path":"code/code"}),
            ),
            (
                "native:data-read",
                FsTool::Read,
                ToolEffect::Read,
                serde_json::json!({"path":"data/code"}),
            ),
            (
                "native:unapproved",
                FsTool::Read,
                ToolEffect::Read,
                serde_json::json!({"path":"unapproved/code"}),
            ),
            (
                "native:escape",
                FsTool::Read,
                ToolEffect::Read,
                serde_json::json!({"path":"code/escape"}),
            ),
            (
                "native:parent",
                FsTool::Read,
                ToolEffect::Read,
                serde_json::json!({"path":"."}),
            ),
        ];
        // An allowed spelling must not disclose the unapproved file through
        // a second filesystem name. The independent host still excludes
        // concurrent outside writers; these existing aliases are factual.
        std::fs::hard_link(&outside, root.join("alias")).unwrap();
        records.push((
            "native:alias",
            FsTool::Read,
            ToolEffect::Read,
            serde_json::json!({"path":"code/alias"}),
        ));
        #[cfg(feature = "git-source-effects")]
        std::fs::hard_link(data.join(".git/config"), root.join("git-alias")).unwrap();
        #[cfg(feature = "git-source-effects")]
        for (id, path) in [
            ("native:git-private", "code/.git/config"),
            ("native:data-private", "data/.git/config"),
            ("native:git-alias", "code/git-alias"),
        ] {
            records.push((
                id,
                FsTool::Read,
                ToolEffect::Read,
                serde_json::json!({"path":path}),
            ));
        }
        records.push((
            "native:data-write",
            FsTool::Write,
            ToolEffect::Write,
            serde_json::json!({"path":"data/code","content":"must not write"}),
        ));
        #[cfg(feature = "git-source-effects")]
        records.push((
            "native:artifact",
            FsTool::Write,
            ToolEffect::Write,
            serde_json::json!({"path":"code/code","content":"artifact boundary"}),
        ));
        records.extend([
            (
                "native:write",
                FsTool::Write,
                ToolEffect::Write,
                serde_json::json!({"path":"code/code","content":"native changed"}),
            ),
            (
                "native:detached",
                FsTool::Write,
                ToolEffect::Write,
                serde_json::json!({"path":"code/code","content":"detached changed"}),
            ),
        ]);
        let records: Vec<_> = records
            .into_iter()
            .map(|(id, tool, effect, arguments)| ToolRecord {
                authored: None,
                call: ToolCall {
                    id: id.into(),
                    name: OperationId::Fs(tool).model_name().into(),
                    arguments,
                },
                effect,
                execution_site: "local".into(),
                status: ToolStatus::Running,
                output: None,
            })
            .collect();
        let mut assistant = Message::text(1025, Role::Assistant, "");
        assistant.tool_calls = records.iter().map(|r| r.call.clone()).collect();
        journal
            .append(1, JournalEntry::Assistant { message: assistant })
            .await
            .unwrap();
        for record in &records {
            journal
                .append(
                    1,
                    JournalEntry::ToolStarted {
                        record: record.clone(),
                        source: Some(ToolSourceEvidence::trusted_host()),
                    },
                )
                .await
                .unwrap();
        }
        let sandbox = attach_source_fixture(
            &store,
            &actor,
            &project,
            &layout,
            &bindings,
            &temp.0.join("sessions.sqlite3"),
            (&session.id, &branch.id),
        );
        let artifact_state = temp.0.join("artifact-state");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&artifact_state)
            .unwrap();
        let artifact_state = artifact_state.canonicalize().unwrap();
        #[cfg(feature = "git-source-effects")]
        let resolver = GitNativeSourceResolver::new(store.clone(), git_handle.clone()).unwrap();
        #[cfg(feature = "git-source-effects")]
        let approval = {
            use aw_git::source_driver::GitSourceLocation;
            use std::os::unix::fs::MetadataExt;
            let approved_directory = |name: &str, path: &std::path::Path, access| {
                let meta = std::fs::metadata(path).unwrap();
                GitSourceApprovalDirectory {
                    location: GitSourceLocation {
                        name: SourceName::new(name).unwrap(),
                        repository: path.to_owned(),
                        repository_identity: (meta.dev(), meta.ino()),
                    },
                    binding_rev: 1,
                    access,
                }
            };
            let spec = || NativeSourceApprovalSpec {
                agent_ref: reference.clone(),
                actor: actor.clone(),
                policy_ref: "host:fixture-native".into(),
                authority_ref: "host:fixture-native-authority".into(),
                authority_generation: 1,
                base: base.clone(),
                // Reverse independent selection; exact Store bindings
                // must be resolved and checked before any artifact state.
                directories: vec![
                    approved_directory("data", &data, SourceAccess::ReadOnly),
                    approved_directory("code", &root, SourceAccess::ReadWrite),
                ],
            };
            assert!(resolver
                .provision_approval(&actor, sandbox.rev + 1, spec(), &artifact_state)
                .is_err());
            let mut wrong = spec();
            wrong.directories[0].binding_rev += 1;
            assert!(resolver
                .provision_approval(&actor, sandbox.rev, wrong, &artifact_state)
                .is_err());
            let mut wrong = spec();
            wrong.directories[0].location.repository_identity =
                wrong.directories[1].location.repository_identity;
            assert!(resolver
                .provision_approval(&actor, sandbox.rev, wrong, &artifact_state)
                .is_err());
            assert_eq!(std::fs::read_dir(&artifact_state).unwrap().count(), 0);
            // The second named root (data) must not receive artifact state
            // while provisioning the first (code). Reject the complete set
            // before any namespace is created, even under Git admin.
            for bad_state in [
                data.join("private-artifacts"),
                data.join(".git/private-artifacts"),
            ] {
                std::fs::DirBuilder::new()
                    .mode(0o700)
                    .create(&bad_state)
                    .unwrap();
                assert!(resolver
                    .provision_approval(&actor, sandbox.rev, spec(), &bad_state)
                    .is_err());
                assert_eq!(std::fs::read_dir(&bad_state).unwrap().count(), 0);
                std::fs::remove_dir(&bad_state).unwrap();
            }
            // Explicit host configuration is the independent selection, not
            // a serialization of the Store grant or an ambient repository.
            // Exercise the same real native route with the configured owner.
            use std::io::Write;
            let process = store.local_process_info().unwrap();
            let config = serde_json::json!({
                "version": 1,
                "store_directory": store.directory().unwrap().canonicalize().unwrap(),
                "store_generation": process.store_generation,
                "manager": actor,
                "actor": actor,
                "agent_ref": reference,
                "sandbox_ref": sandbox.canonical_ref,
                "sandbox_rev": sandbox.rev,
                "policy_ref": "host:fixture-configured-native",
                "base": base,
                "directories": spec().directories.into_iter().map(|directory| serde_json::json!({
                    "name": directory.location.name,
                    "repository": directory.location.repository,
                    "repository_identity": directory.location.repository_identity,
                    "binding_rev": directory.binding_rev,
                    "access": directory.access,
                })).collect::<Vec<_>>(),
            });
            let path = artifact_state.join("git-native.json");
            assert!(resolver
                .provision_configured_approval(&actor, &artifact_state)
                .is_err());
            let mut file = aw_platform::open_private_new(&path).unwrap();
            file.write_all(&serde_json::to_vec(&config).unwrap())
                .unwrap();
            drop(file);
            // Missing/invalid policy, wrong Store generation or exact
            // Sandbox selection, and aliased config files fail before any
            // durable artifact namespace is provisioned.
            for (field, value) in [
                (
                    "store_generation",
                    serde_json::json!(process.store_generation + 1),
                ),
                ("sandbox_ref", serde_json::json!("different-sandbox")),
                ("unknown", serde_json::json!(true)),
            ] {
                let mut wrong = config.clone();
                wrong[field] = value;
                std::fs::write(&path, serde_json::to_vec(&wrong).unwrap()).unwrap();
                assert!(resolver
                    .provision_configured_approval(&actor, &artifact_state)
                    .is_err());
                assert_eq!(std::fs::read_dir(&artifact_state).unwrap().count(), 1);
            }
            std::fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
            let alias = artifact_state.join("config-alias");
            std::fs::hard_link(&path, &alias).unwrap();
            assert!(resolver
                .provision_configured_approval(&actor, &artifact_state)
                .is_err());
            std::fs::remove_file(alias).unwrap();
            let wrong_manager = PrincipalId::new("internal:fixture:wrong-manager").unwrap();
            assert!(resolver
                .provision_configured_approval(&wrong_manager, &artifact_state)
                .is_err());
            assert_eq!(std::fs::read_dir(&artifact_state).unwrap().count(), 1);
            resolver
                .provision_configured_approval(&actor, &artifact_state)
                .unwrap()
        };
        #[cfg(not(feature = "git-source-effects"))]
        let approval = NativeSourceApproval::pin(
            store.clone(),
            NativeSourceApprovalSpec {
                agent_ref: reference.clone(),
                actor: actor.clone(),
                policy_ref: "host:fixture-native".into(),
                authority_ref: "host:fixture-native-authority".into(),
                authority_generation: 1,
                base: base.clone(),
                // Reverse input order deliberately; the policy uses canonical
                // name order and retains each original artifact owner.
                directories: vec![
                    NativeSourceDirectorySpec::durable(
                        VersionedSourceBinding {
                            binding: bindings[1].clone(),
                            binding_rev: 1,
                        },
                        GrantSpec::read(&data),
                        &artifact_state,
                    )
                    .unwrap(),
                    NativeSourceDirectorySpec::durable(
                        VersionedSourceBinding {
                            binding: bindings[0].clone(),
                            binding_rev: 1,
                        },
                        GrantSpec::read_write(&root),
                        &artifact_state,
                    )
                    .unwrap(),
                ],
            },
        )
        .unwrap();
        let artifact_registry = reopen_source_artifacts(&root, &artifact_state).unwrap();
        let fixture_backend = CapabilitySet::open_prepared(
            &base,
            [PreparedGrant::new(
                GrantSpec::read_write(&root),
                artifact_registry.clone(),
            )],
        )
        .unwrap();
        let database = temp.0.join("sessions.sqlite3");
        let artifact_revision = u64::from(cfg!(feature = "git-source-effects"));
        let set = SourceMutationSet::from_bindings(&bindings).unwrap();
        let agent_binding =
            AgentExecutionBinding::from_trusted_host(&reference, &session.id, &branch.id).unwrap();
        // Physical approval and Agent access alone cannot mint a Store grant.
        assert!(approval.preflight(&store, &actor, &agent_binding).is_err());
        let drivers = SandboxDriverRegistry::new();
        let handle = drivers
            .register(
                DriverKey::builtin("native-filesystem").unwrap(),
                NativeFilesystemDriver,
            )
            .unwrap();
        #[cfg(feature = "git-source-effects")]
        let host = GitNativeSourceHost::new(
            approval.clone(),
            git_handle,
            drivers.clone(),
            handle.clone(),
        )
        .unwrap();
        #[cfg(feature = "git-source-effects")]
        assert_eq!(host.publish_grant(&actor, 0).unwrap().revision, 1);
        #[cfg(not(feature = "git-source-effects"))]
        assert_eq!(approval.publish_grant(&actor, 0).unwrap().revision, 1);
        assert_eq!(
            approval
                .preflight(&store, &actor, &agent_binding)
                .unwrap()
                .sources[0]
                .access,
            SourceAccess::ReadWrite
        );
        #[cfg(feature = "git-source-effects")]
        {
            // A newly loaded decision cannot silently inherit a previous
            // durable grant even for the same unchanged trusted policy.
            let reloaded = resolver
                .provision_configured_approval(&actor, &artifact_state)
                .unwrap();
            assert_ne!(
                reloaded.read().unwrap().policy().evidence.authority_ref,
                approval.read().unwrap().policy().evidence.authority_ref,
            );
            assert!(reloaded.preflight(&store, &actor, &agent_binding).is_err());
            assert!(reloaded.revoke().await);
        }
        assert!(approval
            .preflight(&SessionStore::in_memory().unwrap(), &actor, &agent_binding)
            .is_err());
        let wrong =
            AgentExecutionBinding::from_trusted_host(&reference, "other-session", &branch.id)
                .unwrap();
        assert!(approval.preflight(&store, &actor, &wrong).is_err());

        // No ambient root or private-artifact reconciliation during
        // registration, even when the policy has already been approved.
        let ambient = temp.0.join("unapproved-root");
        let mut options = LocalToolOptions::new(&ambient, ToolMode::Workspace);
        options.selected_tools = vec!["read".into(), "write".into()];
        let builder = Agent::builder().model(
            Arc::new(NoInference),
            AgentOptions::new("fixture", "fixture"),
        );
        #[cfg(feature = "git-source-effects")]
        {
            // The concrete host activation composition uses the same
            // original tool registry and the same native-only builder.
            let mut explicit = options.clone();
            explicit.operation_router = Arc::new(Default::default());
            let configured = host
                .configure(
                    &store,
                    actor.clone(),
                    agent_binding.clone(),
                    Agent::builder().model(
                        Arc::new(NoInference),
                        AgentOptions::new("fixture", "fixture"),
                    ),
                    &explicit,
                )
                .unwrap()
                .build()
                .unwrap();
            assert_eq!(configured.registered_tool_names(), ["read", "write"]);
            assert!(!explicit.operation_router.is_installed().unwrap());
            assert!(configured
                .registered_hook_names()
                .iter()
                .any(|name| name == "host-source-filesystem"));
            explicit.selected_tools.push("bash".into());
            assert!(host
                .preflight(&store, &actor, &agent_binding, &explicit)
                .is_err());
        }
        #[cfg(feature = "git-source-effects")]
        let resolve = {
            let host = host.clone();
            move |ctx: &ToolContext, tool: FsTool| host.resolve(ctx, tool)
        };
        #[cfg(not(feature = "git-source-effects"))]
        let resolve = {
            let approval = approval.clone();
            move |_: &ToolContext, tool: FsTool| {
                let authority = approval.read()?;
                let mut roots = authority.roots().to_vec();
                if tool.action() == aw_tools::filesystem::access::Action::Read {
                    for root in &mut roots {
                        root.source.access = SourceAccess::ReadOnly;
                    }
                }
                let layout =
                    ApprovedSourceLayout::pin(authority.base(), roots, std::iter::empty())?;
                Ok(NativeSourceAdmission { authority, layout })
            }
        };
        let route = Arc::new(
            SourceFilesystemRoute::new(
                store.clone(),
                agent_binding.clone(),
                drivers.clone(),
                handle.clone(),
                builder.tool_binding_authority(),
                options.limits,
                resolve,
            )
            .unwrap(),
        );
        let agent = route
            .clone()
            .configure(builder, actor.clone(), &options)
            .unwrap()
            .build()
            .unwrap();
        assert!(!ambient.exists());
        let mut final_records = Vec::new();
        for mut record in records {
            let id = record.call.id.clone();
            let ctx = ToolContext {
                actor: actor.clone(),
                turn_id: 1,
                call_id: id.clone(),
                source: ToolSource::trusted_host(),
                effect: record.effect.clone(),
                execution_site: "local".into(),
                cancellation: CancellationToken::new(),
                result_budget_bytes: options.limits.result_bytes,
                identity: identity.clone(),
                scope: Some(InvocationScope {
                    session_id: session.id.clone(),
                    branch_id: branch.id.clone(),
                }),
                execution_owner: Some(agent_binding.clone()),
                resource_domain: None,
                execution_scope: None,
                live_step_gate: None,
            };
            let op = OperationId::from_model_name(&record.call.name).unwrap();
            if id == "native:read" {
                assert!(route
                    .execute(
                        op,
                        ctx.clone(),
                        &serde_json::json!({"path":"code/escape"}),
                        Arc::new(NoFallback)
                    )
                    .await
                    .is_err());
            }
            if id == "native:detached" {
                // The preceding completed native write missed its hook.
                // Consume the existing positive fact, not another effect.
                assert_eq!(
                    store
                        .sandbox_get(&actor, &sandbox.canonical_ref)
                        .unwrap()
                        .rev,
                    sandbox.rev + 1 + artifact_revision
                );
                assert_eq!(
                    store
                        .sandbox_recover_tool_source_effect(
                            &actor,
                            &reference,
                            1,
                            "native:write",
                            |_| panic!("recorded native proof cannot need reinspection")
                        )
                        .unwrap(),
                    SandboxEffectOutcome::Settled
                );

                let lock = fixture_backend
                    .lock(&["code/code".into()], &|| false)
                    .unwrap();
                let mut pending =
                    route.execute(op, ctx, &record.call.arguments, Arc::new(NoFallback));
                tokio::select! {
                    result = &mut pending => panic!("native worker finished before pause: {result:?}"),
                    _ = wait_claim(&database, &id) => {},
                }
                drop(pending);
                assert_eq!(std::fs::read(root.join("code")).unwrap(), b"native changed");
                // Every exposed root is claimed, including the read-only
                // data source while the writable code worker is detached.
                for binding in &bindings {
                    let source =
                        SourceMutationSet::from_bindings(std::slice::from_ref(binding)).unwrap();
                    assert!(store
                        .acquire_source_mutation_barrier(&source, "host:detached-active")
                        .is_err());
                }
                assert!(approval.request_withdrawal());
                assert!(!approval.request_withdrawal());
                assert!(approval.read().is_err());
                let revoke = approval.revoke();
                tokio::pin!(revoke);
                tokio::select! {
                    biased;
                    _ = &mut revoke => panic!("withdrawal released a live detached worker"),
                    _ = std::future::ready(()) => {},
                }
                assert!(approval.read().is_err());
                drop(lock);
                assert!(tokio::time::timeout(Duration::from_secs(5), &mut revoke)
                    .await
                    .unwrap());
                assert_eq!(
                    std::fs::read(root.join("code")).unwrap(),
                    b"detached changed"
                );
                // Guard release follows durable worker quiescence. There
                // is still no ToolFinished for the dropped async result.
                assert!(store
                    .acquire_source_mutation_barrier(&set, "host:detached-unrecorded")
                    .is_err());
                assert!(store
                    .sandbox_recover_tool_source_effect(&actor, &reference, 1, &id, |_| panic!(
                        "unfinished Run cannot release the source"
                    ))
                    .is_err());
                record.status = ToolStatus::Interrupted;
                final_records.push(record);
                continue;
            }
            let lock = (id == "native:artifact").then(|| {
                fixture_backend
                    .lock(&["code/code".into()], &|| false)
                    .unwrap()
            });
            let mut pending = route.execute(op, ctx, &record.call.arguments, Arc::new(NoFallback));
            if let Some(lock) = lock {
                tokio::select! {
                    result = &mut pending => panic!("native worker finished before artifact boundary: {result:?}"),
                    _ = wait_claim(&database, &id) => {},
                }
                // Simulate loss at the real durable Stage reservation /
                // finalization boundary while original source custody is
                // held. Keep the actual private file and its exact record.
                use aw_tools::filesystem::private_artifact::{Kind, ObjectIdentity};
                use std::{
                    io::Write,
                    os::unix::fs::{MetadataExt, OpenOptionsExt},
                };
                let identity = |path: &std::path::Path| {
                    let meta = std::fs::symlink_metadata(path).unwrap();
                    ObjectIdentity {
                        volume: meta.dev(),
                        object: meta.ino(),
                    }
                };
                let name = ".aw-stage-recovery-fixture.tmp";
                let mut reservation = artifact_registry
                    .reserve_name(Kind::Stage, String::new(), identity(&root), name.into())
                    .unwrap();
                let path = root.join(name);
                let mut file = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&path)
                    .unwrap();
                let lease = reservation.finalize(identity(&path)).unwrap();
                file.write_all(b"unpublished private bytes").unwrap();
                file.sync_all().unwrap();
                drop(file);
                drop(lease);
                std::fs::write(root.join(".aw-stage-unowned-fixture.tmp"), b"keep").unwrap();
                drop(lock);
            }
            let output = pending.await.unwrap();
            match id.as_str() {
                "native:read" => assert!(output.content.contains("initial") && !output.is_error),
                "native:data-read" => {
                    assert!(output.content.contains("read-only data") && !output.is_error)
                }
                "native:escape" | "native:alias" => {
                    assert!(output.is_error && !output.content.contains("protected"))
                }
                "native:unapproved" | "native:parent" => {
                    assert!(output.is_error && !output.content.contains("unapproved secret"))
                }
                "native:data-write" => {
                    assert!(output.is_error);
                    assert_eq!(std::fs::read(data.join("code")).unwrap(), b"read-only data");
                }
                #[cfg(feature = "git-source-effects")]
                "native:git-private" | "native:data-private" | "native:git-alias" => {
                    assert!(output.is_error && !output.content.contains("repositoryformatversion"))
                }
                "native:artifact" => assert!(
                    !output.is_error
                        && std::fs::read(root.join("code")).unwrap() == b"artifact boundary"
                ),
                "native:write" => assert!(
                    !output.is_error
                        && std::fs::read(root.join("code")).unwrap() == b"native changed"
                ),
                _ => unreachable!(),
            }
            assert!(approval.read().is_ok());
            for binding in &bindings {
                let source =
                    SourceMutationSet::from_bindings(std::slice::from_ref(binding)).unwrap();
                assert!(store
                    .acquire_source_mutation_barrier(&source, "host:before-receipt")
                    .is_err());
            }
            assert!(store
                .sandbox_settle_recorded_tool_source_effect(&actor, &reference, 1, &id)
                .is_err());
            record.status = if output.is_error {
                ToolStatus::Failed
            } else {
                ToolStatus::Succeeded
            };
            record.output = Some(output.clone());
            journal
                .append(
                    1,
                    JournalEntry::ToolFinished {
                        record: record.clone(),
                    },
                )
                .await
                .unwrap();
            #[cfg(feature = "git-source-effects")]
            if id == "native:artifact" {
                use aw_git::source_driver::GitSourceLocation;
                use std::os::unix::fs::MetadataExt;
                struct RecoveryFence<'a> {
                    locations: Vec<GitSourceLocation>,
                    _guard: std::sync::RwLockReadGuard<'a, ()>,
                }
                impl crate::source_checkpoint::GitSourceFence for RecoveryFence<'_> {
                    fn locations(&self) -> &[GitSourceLocation] {
                        &self.locations
                    }
                }
                // All fixture writers have completed. This independent
                // fixture owner protects both the original source set and
                // its persistent artifact namespace through settlement.
                let authority = std::sync::RwLock::new(());
                let authorize = |recovery: &aw_store::SandboxToolRecovery, state: PathBuf| {
                    assert_eq!(recovery.original.call.id, id);
                    assert_eq!(recovery.terminal.status, ToolStatus::Succeeded);
                    let locations = [("code", &root), ("data", &data)]
                        .map(|(name, path)| {
                            let meta = std::fs::metadata(path).unwrap();
                            GitSourceLocation {
                                name: SourceName::new(name).unwrap(),
                                repository: path.clone(),
                                repository_identity: (meta.dev(), meta.ino()),
                            }
                        })
                        .to_vec();
                    Ok((
                        RecoveryFence {
                            locations,
                            _guard: authority.read().unwrap(),
                        },
                        state,
                    ))
                };
                assert_eq!(
                    store
                        .sandbox_settle_recorded_tool_source_effect(&actor, &reference, 1, &id)
                        .unwrap(),
                    None
                );
                assert!(root.join(".aw-stage-recovery-fixture.tmp").is_file());
                let wrong_state = temp.0.join("unprovisioned-artifact-state");
                std::fs::DirBuilder::new()
                    .mode(0o700)
                    .create(&wrong_state)
                    .unwrap();
                assert!(resolver
                    .recover(
                        &drivers,
                        &handle,
                        &actor,
                        NativeSourceRecoveryTarget {
                            agent_ref: &reference,
                            turn_id: 1,
                            call_id: &id
                        },
                        |recovery| authorize(recovery, wrong_state.canonicalize().unwrap()),
                    )
                    .is_err());
                assert!(root.join(".aw-stage-recovery-fixture.tmp").is_file());
                assert!(store
                    .acquire_source_mutation_barrier(&set, "host:unresolved-artifact")
                    .is_err());
                assert_eq!(
                    resolver
                        .recover(
                            &drivers,
                            &handle,
                            &actor,
                            NativeSourceRecoveryTarget {
                                agent_ref: &reference,
                                turn_id: 1,
                                call_id: &id
                            },
                            |recovery| authorize(recovery, artifact_state.clone()),
                        )
                        .unwrap(),
                    SandboxEffectOutcome::Settled
                );
                assert!(!root.join(".aw-stage-recovery-fixture.tmp").exists());
                assert!(artifact_registry.records().unwrap().is_empty());
                assert_eq!(
                    std::fs::read(root.join(".aw-stage-unowned-fixture.tmp")).unwrap(),
                    b"keep"
                );
                assert_eq!(
                    std::fs::read(root.join("code")).unwrap(),
                    b"artifact boundary"
                );
                assert_eq!(
                    resolver
                        .recover(
                            &drivers,
                            &handle,
                            &actor,
                            NativeSourceRecoveryTarget {
                                agent_ref: &reference,
                                turn_id: 1,
                                call_id: &id
                            },
                            |_| -> Result<(RecoveryFence<'_>, PathBuf)> {
                                panic!("released original effect cannot inspect again")
                            },
                        )
                        .unwrap(),
                    SandboxEffectOutcome::Settled
                );
            }
            if id != "native:write" {
                // Real original post-journal hook; no extra execution or
                // model-visible result projection.
                route
                    .on_hook(
                        HookContext {
                            profile: "fixture",
                            model: "fixture",
                            ..HookContext::new(1, &identity)
                        },
                        HookEvent::ToolResult {
                            call: record.call.clone(),
                            receipt: output.clone(),
                            visible: output,
                        },
                    )
                    .await
                    .unwrap();
                store
                    .acquire_source_mutation_barrier(&set, "host:after-receipt")
                    .unwrap()
                    .settle(SourceMutationOutcome::Settled)
                    .unwrap();
            }
            final_records.push(record);
        }
        // The detached write physically finished and recorded its own
        // quiescence, but the Sandbox revision awaits original Run closure.
        assert_eq!(
            store
                .sandbox_get(&actor, &sandbox.canonical_ref)
                .unwrap()
                .rev,
            sandbox.rev + 2 + artifact_revision
        );
        assert_eq!(std::fs::read(&outside).unwrap(), b"protected");
        assert!(approval.read().is_err());
        assert!(approval.publish_grant(&actor, 1).is_err());
        assert!(
            store
                .sandbox_grant_status(&actor, &reference)
                .unwrap()
                .active
        );
        assert!(approval.preflight(&store, &actor, &agent_binding).is_err());
        #[cfg(feature = "git-source-effects")]
        assert!(host
            .preflight(&store, &actor, &agent_binding, &options)
            .is_err());
        // No synthesized ToolFinished: the original journal owner recovers
        // this lost Run on reopen.
        drop(agent);
        drop(options);
        drop(route);
        drop(fixture_backend);
        drop(artifact_registry);
        #[cfg(feature = "git-source-effects")]
        drop(resolver);
        #[cfg(feature = "git-source-effects")]
        drop(host);
        drop(approval);
        drop(journal);
        drop(store);
        let store = SessionStore::open_with_sources(&temp.0, registry, limit).unwrap();
        let recovered_turn: Turn = {
            let c = Connection::open(temp.0.join("sessions.sqlite3")).unwrap();
            let payload: String = c.query_row(
                "SELECT n.payload FROM runs r JOIN nodes n ON n.id=r.final_node WHERE r.session_id=?1 AND r.turn_id=1 AND r.status='interrupted'",
                [&session.id], |row| row.get(0)
            ).unwrap();
            serde_json::from_str(&payload).unwrap()
        };
        assert_eq!(
            serde_json::to_value(&recovered_turn.tool_records).unwrap(),
            serde_json::to_value(&final_records).unwrap()
        );
        assert!(recovered_turn.needs_reconciliation);
        for id in ["native:write", "native:detached"] {
            assert_eq!(
                store
                    .sandbox_recover_tool_source_effect(&actor, &reference, 1, id, |_| panic!(
                        "recorded quiescence needs no external reinspection"
                    ))
                    .unwrap(),
                SandboxEffectOutcome::Settled
            );
        }
        assert_eq!(
            store
                .sandbox_settle_recorded_tool_source_effect(&actor, &reference, 1, "native:write")
                .unwrap(),
            Some(SandboxEffectOutcome::Settled)
        );
        assert_eq!(
            store
                .sandbox_get(&actor, &sandbox.canonical_ref)
                .unwrap()
                .rev,
            sandbox.rev + 3 + artifact_revision
        );
        assert!(store.activate(&actor, &session.id, &branch.id).is_err());
    }
}
