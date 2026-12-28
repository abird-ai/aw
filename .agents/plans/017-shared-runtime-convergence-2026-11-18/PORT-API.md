# AW 0.17 → Dotlink 0.18: shared execution contracts

**Implemented locally; publication and native acceptance pending.**
Baseline: AW `65ff0d4d`; Dotlink `590163c` on AW `39b90cd2`. Port reference:
Dotlink `v0.17.9` (`576d0a1`), including `4731b1d` and `64e3bd8`.
See the [Process contract](../dl200-unified-jobs-agent-events-2026-11-20/SPEC.md)
and Dotlink's `017-main-shared-consumer-backport-2026-11-18/V0174-EQUIVALENCE.md`.

Design sketches, not a second API reference. Use the owning Rust source for
exact signatures. One Process, one terminal fact, one Job owner.

- [AW](#1-aw-contract): launch → evidence → shell verdict → output → discovery.
- [Dotlink](#2-dotlink-consumer): policy → execution → settlement → public MCP.
- **Rust source break** for terminal/stream/page/ACK literals and exhaustive
  event matches. Update AW consumers in the same release. No new service,
  scheduler, journal, tool, grant, durable format or AW control protocol.

## 1. AW contract

### 1.1 Launch the intended command, not an inferred exit code — R1

`aw-process` owns the launch and evidence channel. The host supplies an
already-authorized command, not an execution-policy callback. Keep the current
`Process::spawn`, `spawn_with_containment` and `spawn_protocol` entry points.
Direct and wrapped calls use the same private spawn path, lane and fence.
AW and Dotlink executables call Unix `aw_platform::reset_child_signal()`
before any runtime or child probes. A parent ignoring SIGCHLD must not
cause auto-reaping; a library spawn never resets a host signal handler.

```rust
// aw_process — new, opaque, consumed once; not Clone or serializable.
pub struct Launch { /* private */ }

impl Launch {
    pub fn direct(command: tokio::process::Command) -> Self;

    #[cfg(all(target_os = "linux", feature = "bubblewrap"))]
    pub fn bubblewrap<K: AsRef<OsStr>, V: AsRef<OsStr>>(
        launcher: tokio::process::Command, // trusted option prefix only
        argv: impl IntoIterator<Item = impl AsRef<OsStr>>,
        environment: impl IntoIterator<Item = (K, V)>, // guest only
    ) -> Result<Self>;

    #[cfg(all(target_os = "linux", feature = "bubblewrap"))]
    pub fn observer_binding() -> [u8; 32]; // target observer + report protocol identity
}

impl Process {
    pub async fn spawn_prepared(
        launch: Launch,
        options: SpawnOptions,
        minimum: ContainmentRequirement,
    ) -> Result<Self>;
}

// aw_tools::sandbox_linux::BwrapPlan — new split at the existing command_start.
// Used by AW's own adapter. No dependency from aw-tools back to aw-process.
impl BwrapPlan {
    pub fn command_parts(&self) -> (
        std::process::Command, impl Iterator<Item = (&OsString, &OsString)>, &[OsString]
    );
}
```

`command_parts()` retains the pinned FDs in the launcher, excludes the `--`
separator and borrows the original guest argv. Do not parse a finished command
line, recover argv from text or change the human PTY path. The Linux feature
packages a target-built, AW-owned observer with the product. No runtime helper
search, second installed executable, host CLI mode or new dependency on MCP.
Linux `aw_platform::{executable_memfd, seal_memfd}` handles creation and
sealing for both the observer and Dotlink's trusted executable snapshots.
Only an unsupported flag permits legacy creation; policy errors propagate.
Non-executable inputs still require `MFD_NOEXEC_SEAL`.

- The pinned launcher, policy, mounts and approved guest command remain host
  inputs. AW installs the observer **before** the guest argv. Include the
  observer implementation in the existing launch binding; no silent replay
  of a differently bound plan. The helper is not launched during preparation.
- Private per-launch, bounded, one-way reporter. Only the trusted observer
  holds the writer. Protect it from guest inheritance, reopening and imitation.
  Retain a validated command exit as soon as witnessed, then pre-cleanup
  occupancy. Reject invalid identity, framing, ordering and duplicates. Reports
  cannot be supplied via stdout, stderr, environment or an MCP argument.
- If no valid inner exit was witnessed, report `Unknown`, even if the launcher
  exited 0 or 137. A later stop or missing occupancy does not erase an already
  established exit. A missing or conflicting occupancy is `Unknown`.
- **Observation is not containment proof.** A prepared prefix is not proof of
  namespace isolation. Keep `ClosedDescendants` refused on Unix until an
  independently qualified backend can guarantee it. No direct fallback on
  failure. Never turn a negative direct Unix group scan into `Empty`.
- AW `PreparedPipeLaunch<P>` carries `Launch` instead of `Command` internally.
  `from_trusted_command` wraps direct commands. The sandbox path uses
  `let (prefix, env, argv) = plan.command_parts();`, extends that guest argv with
  the existing per-call `shell_args`, then calls
  `Launch::bubblewrap(prefix.into(), &guest, env)?`. Bind `Launch::observer_binding()`
  beside `plan.runtime_binding()` for this launch path only. Keep the host
  pins, veto, original `SpawnOnce` and last-moment authorization fence.
- `SpawnControl::{new,new_fenced}`, `SpawnOptions`, absolute deadline,
  `wait`, `wait_interactive`, `stop_with`, `Error::proves_no_start()` and
  `ProcessResult::closed_scope_empty()` keep their existing contracts.

### 1.2 Preserve independent terminal facts — R2

`aw_tools::filesystem::runner` owns values, not OS resources. Keep
`ProcessExit::{Code(i32), Signal(i32), Unknown}`, `Occupancy::{Empty, Live,
Unknown}` and `execution_stop::{StopRecord, StopReason, StopEvidence,
StopTracker}`. Use small `Copy` facts; no heap allocation per observation.

```rust
// New. Physical pipe ending and retention I/O are independent.
pub enum Drain { Eof, CutShort, ReadError, Unknown }
pub enum SinkState { NotAttached, Finished, Failed, Unknown }

pub struct StreamCapture {
    pub observed_bytes: u64,
    pub drain: Drain,
    pub sink: SinkState,
    pub truncated: bool, // retention limit, not a missed EOF
}
impl StreamCapture {
    pub const fn exact_total(self) -> Option<u64>; // Some only for Eof
    pub const fn complete(self) -> bool;          // EOF + no failed/unknown sink
    pub const fn failed(self) -> bool;            // read error or known sink error
}

// Changed: replace six flat fields, do not keep parallel booleans.
pub struct ProcessOutputMeta {
    pub stdout: StreamCapture,
    pub stderr: StreamCapture,
}
impl ProcessOutputMeta {
    pub const fn complete(&self) -> bool;
}

pub enum Cleanup { Signalled, NoTarget, Failed, Unknown }

pub struct ProcessTerminal {
    pub exit: ProcessExit,          // command, not launcher
    pub stop: Option<StopRecord>,   // first reason + reconciled command evidence
    pub cleanup: Option<Cleanup>,   // independent scope sweep, if attempted
    pub occupancy: Occupancy,       // immutable pre-sweep observation
    pub output: ProcessOutputMeta,
}
impl ProcessTerminal {
    pub const fn stop_reason(self) -> Option<StopReason>; // only proven command cause
    pub fn status(self) -> Status;                        // general Process
    pub fn shell_status(self) -> Status;                  // new, invocation result
    pub fn status_detail(self) -> String;
    pub fn compact_result(self) -> String;                // ShellNode result
}
```

```rust
// aw-platform-{unix,win} via aw-platform: backend seam for aw-process only.
// The existing terminate() -> io::Result<bool> conflates the two errors below.
pub enum ScopeTermination {
    Signalled,
    NoTarget,
    Failed,
    Unconfirmed,
}
pub fn terminate_observed(scope: &mut DirectScope) -> ScopeTermination;
```

A **single** bounded operation backs both entries. The Process calls
`terminate_observed` for the recorded sweep, maps it to `Cleanup` and retains no OS message in the
shared receipt. Preserve Darwin's proven-empty exception and Windows' original
Job handle. An operation failure does not prove a surviving process.

`aw-process` is the sole producer for launched work. `stop` retains a requested
reason with inconclusive evidence, but that is not a proven cause. Reconcile
physical status, timing and target before projecting a reason. A stop that
only affected descendants cannot be attributed to the command. A distinct
housekeeping sweep goes in `cleanup`, not a second reason. A force-stop can
produce both facts: `cleanup=Failed` for a rejected scope sweep and
`stop=stopped(Timeout)` if the fallback demonstrably stopped the command.
Platform implementations retain definite failure vs missing evidence before
mapping a command attempt to the existing `StopEvidence`. Neither `Signalled` nor
`Stopped` proves closed-scope quiescence. On a racing natural exit retain the
request, not a terminal stop attribution.

Record reader EOF independently of sink completion. A short retained prefix
may be intentional even after a clean EOF. A failed sink can coexist with a
known pipe total. `StreamSnapshot.head`/`tail` are previews, not the durable
spool. Do not treat a preview cap, a transport fit or a drain cutoff as a
spool truncation. Derive retention truncation from the active sink when
attached, not the preview. No changes to serialized `task::StreamSummary`.

```rust
// aw_tools::execution_stop — define Cleanup here (re-export in runner).
// Retain existing attempt hook; add one fallback.
pub enum ExecutionLifecycleEvent {
    ProcessStop { record: StopRecord },
    ProcessAbandoned { cleanup: Option<Cleanup> }, // new
}
pub trait ExecutionEventSink: Send + Sync {
    fn record(&self, event: ExecutionLifecycleEvent);
}
```

The private launch guard follows actual child custody, including handoff from
an async spawn lane. Emit abandonment once only if launched custody is lost
without a normal result. Never emit it on proven no-start or ordinary Drop
following settlement. Drop cannot await, write logs synchronously under a
manager lock or invent a successful cleanup. This is an in-process observation,
not a guarantee after host death. Normal completion returns the existing
`ProcessResult`; do not publish a second terminal callback.

### 1.3 One shell verdict — A1

`Status { primary, more, incomplete }` stays the existing Job/Graph type.
`ProcessTerminal::shell_status()` is the only shell classification rule.

| Evidence | Shell primary | Independent detail |
| --- | --- | --- |
| Exit 0, no proven failure | `Ok` | `Unknown` occupancy is not `Live` |
| Exit 0 with `Live` occupancy | `Fail` | Keep exit 0; not an MCP protocol failure |
| Nonzero exit, signal or proven stop | `Fail` | Keep both physical exit and proven cause |
| Unproven ending without a proven stop | `Unknown` | Never infer successful execution or safe retry |
| Bounded drain cutoff | Preserve primary | `incomplete=true`; exact total absent on that stream |
| Known capture error | `Fail` if otherwise `Ok` | Keep exit; `incomplete=true` |
| Definite scope cleanup failure | `Fail` if otherwise `Ok` | `incomplete=true`; preserve first cause |
| Unconfirmed cleanup or sink | Preserve primary | `incomplete=true`; surface uncertainty |
| Retention truncation alone | Preserve primary | Does not imply incomplete drain |

`compact_result()` uses the shell verdict. `status_detail()` and shared
receipt rendering expose occupancy and per-stream facts, never Dotlink JSON
or an inferred sender. Do not reclassify an already committed Job when
rendering. A journal-unknown Job remains unknown even with a known exit.

```rust
// aw_tools::filesystem::job_manager — existing. No new scheduler or settlement API.
pub struct ProcessSettlement {
    pub coordinate: usize,
    pub expected: NodeState,
    pub terminal: ProcessTerminal,
    pub status: Status,
    pub sequence: u64,
}
impl JobManager {
    pub fn settle_process_with_status(
        &self, id: &str, settlement: ProcessSettlement,
        persist: impl FnOnce(&str, Transition) -> Result<(), JournalError>,
    ) -> Result<Status, Error>;
}
```

Both AW's shell adapter and Dotlink's standalone and Graph shell paths use
`shell_status()` **before** resolving dependencies. Job-level publication
failure can narrow success; it cannot change the physical terminal. Leave
non-shell `status()` and generic settlement available. No new Task authority:
keep `TaskTerminalDetail` as the narrow exit/stop projection. A host already
holding its authorized full terminal can render richer failure data from it.

### 1.4 Owner-scoped status, pages and ACK — A2

Keep `JobRef`, `FiniteJobKind`, `Snapshot`, `NodeStatus`, `OutputOwner`,
`OutputStream`, `OutputPosition::{Absolute, Tail}` and the existing leases.
New views are read-only projections, not handles or cached scheduler state.

```rust
// aw_tools — shared display metadata for shell and Batch constructors.
pub struct ExecutionDescription(Arc<str>);
impl ExecutionDescription {
    pub const MAX_CHARS: usize = 255;
    pub fn new(text: &str) -> Result<Self, &'static str>;
    pub fn validate(text: &str) -> Result<&str, &'static str>;
    pub fn parameter() -> serde_json::Value;
    pub fn as_str(&self) -> &str;
}

// aw_tools::filesystem::job_manager — new
pub struct OutputObligation {
    pub unacked_bytes: u64,
    pub pending_streams: usize, // an empty stream may still require Finish
}
pub struct JobObservation {
    pub reference: JobRef,
    pub kind: FiniteJobKind,
    pub description: Option<ExecutionDescription>,
    pub snapshot: Snapshot,
    pub node: Option<NodeStatus>, // Process root: node 1; Graph root: None
    pub outstanding: OutputObligation,
}
impl JobObservation {
    pub fn running_process(&self) -> bool; // selected, Running, not cancelling/ambiguous
}
impl JobManager {
    pub fn observe_job(&self, reference: &JobRef) -> Result<JobObservation, Error>;
    pub fn observe_for_owner(
        &self, reference: &JobRef, owner: OutputOwner,
    ) -> Result<JobObservation, Error>;
}
```

Retain the root description on the admitted Graph, outside the compiled
fingerprint. Expose it to authorized live Job readers; keep the original on
replay. Native Activity uses the local transcript's validated argument, not
file-filtered rows or a new durable field. No change to signed request binding. Model text
is display-only, never an execution identity, grant, result or replacement for
the actual command or Batch operations in approvals.

Check exposure and exact owner/selection before disclosure. Use `observe_job`
for the original Job owner, `observe_for_owner` for a specific lease owner.
Both sample one manager revision and only the selected owner's obligations.
Never infer Process from `total == 1`; use the immutable kind at admission.
A Graph root never borrows a node's terminal or deadline, even at handoff.
No read, credit, ACK or new owner.
Use existing `spool_usage()` only for a host authorized to show that entire
session's pressure; do not infer global usage from one owner's obligations.

```rust
// Changed OutputPage. Current numeric total_bytes is an observed count.
pub struct OutputPage {
    pub offset: u64,
    pub bytes: Vec<u8>,
    pub next_offset: Option<u64>,
    pub writer_finished: bool,
    pub truncated: bool,
    pub retained_bytes: u64,
    pub observed_bytes: u64,
    // private: source kind and matching terminal stream evidence, if known
}
impl OutputPage {
    pub fn capture(&self) -> Option<StreamCapture>;
    pub fn exact_total(&self) -> Option<u64>;
    pub fn retained_complete(&self, represented: usize) -> bool;

    // Existing plain rendering, plus a new reusable prefix fitter for richer envelopes.
    pub fn render(&self, encoding: JobReadEncoding, budget: SerializedResultBytes)
        -> Result<(String, usize), &'static str>;
    pub fn fit<T, E>(
        &self, encoding: JobReadEncoding,
        project: impl FnMut(OutputChunk<'_>) -> Result<Option<T>, E>,
    ) -> Result<Option<(T, usize)>, E>;
}
pub struct OutputChunk<'a> {
    pub data: &'a str,             // UTF-8 lossy or Base64, never the envelope
    pub next_offset: u64,          // absolute, raw
    pub retained_complete: bool,
}

// Extend the current output_owner_state() projection, not StreamSummary on disk.
pub struct OutputOwnerState {
    pub delivered_through: Option<u64>, // None vs a delivered empty prefix
    pub through: u64,
    pub acknowledged: bool,
    pub released: bool,
}

// Changed: add outstanding at the logical commit, in the exact ACK scope.
pub struct OutputAck {
    pub changed: bool,
    pub released: bool, // physical release, not just this owner's decision
    pub outstanding: OutputObligation,
}

impl JobManager {
    // Existing. StagedOutputRange additionally binds the original reader.
    pub fn stage_output_page_for_owner(
        &self, id: &str, coordinate: usize, stream: OutputStream,
        owner: OutputOwner, position: OutputPosition, limit: usize,
    ) -> Result<(OutputPage, StagedOutputRange), Error>;

    // New: consume the pinned range for its existing owner; no enrollment.
    pub fn credit_staged_output(
        &self, id: &str, range: StagedOutputRange, represented: usize,
    ) -> Result<(), Error>;

    // Existing: no credit from either tail.
    pub fn process_tail_for_owner(
        &self, id: &str, coordinate: usize, owner: OutputOwner, limit: usize,
    ) -> Result<(Option<OutputPage>, Option<OutputPage>), Error>;
    pub fn acknowledge_delivered_output(
        &self, id: &str, coordinate: usize, stream: OutputStream,
        owner: OutputOwner, through: u64,
    ) -> Result<OutputAck, Error>;
    pub fn finish_output_for_owner(
        &self, id: &str, node: Option<usize>, view: Option<OutputStream>,
        owner: OutputOwner,
    ) -> Result<OutputAck, Error>;
    pub fn spool_usage(&self) -> Result<(u64, u64), Error>;
}
```

- Resolve the terminal and spool against the same admission and coordinate.
  Before terminal evidence, a closed spool alone cannot establish Process EOF.
  `Result` is a materialized value, not a pipe: exact length requires finalized,
  known production. Return no total on missing proof. Never mix a replacement
  spool with an old terminal. No filesystem I/O under a global manager lock.
- `retained_complete(n)` checks `n <= bytes.len()` and checked `offset+n` at
  the end of a sealed retained view. Not producer EOF, not proof of reading
  `[0, offset)`. `next_offset` belongs to the fetched page; transport replies
  advance by **represented raw bytes**, not the fetched length.
- `fit` shares the existing `output_page.rs` codec and safe prefix boundaries.
  Try the whole page first. A pure projection returns `Ok(None)` only on size
  limits; other errors propagate. Bounded probes, no empty progress on a
  nonempty page, no credit during fitting. One timestamp for all probes.
- Credit rechecks current admission, spool identity, membership, live authority,
  ambiguity, release and length. A legitimate out-of-order read is allowed but
  never advances credit across a gap. Reuse `OwnerAck::mark_contiguous`. No
  changes to enrollment via `deliver_output_to_consumer`. No credit from peek,
  failed fitting, stale scope or control. The host rechecks product permission.
- Through ACK covers a delivered prefix only. Finish can intentionally discard
  unread data only in the authorized terminal scope. Keep atomic validation,
  idempotence, independent owners and `Error::OutputAckCommitted(ack)` when
  cleanup fails after logical commit. Never retry a committed effect to obtain
  a richer receipt. No persisted delivery or replay format changes.

### 1.5 Receipts, exact MCP fitting and discovery — A2/A3

```rust
// aw_tools::receipt — additions under batch + durable; keep render_plain,
// render_handoff, Receipt::Handoff, AckMode::{Through, Finish} and Cancel.
pub fn render_observation(
    view: &JobObservation, next: Option<NextAction>, budget: usize,
) -> Result<String, ToolsetError>;
pub fn render_observation_facts(job: &JobObservation, budget: usize)
    -> Result<String, ToolsetError>;
pub fn append_observation_hints(
    text: &mut String, job: &JobObservation, next: Option<NextAction>, budget: usize,
);
pub fn render_output_ack(
    reference: &JobRef, mode: AckMode, ack: OutputAck, budget: usize,
) -> Result<String, ToolsetError>;
pub enum NextAction { ObserveJob, ReadOrFinish, ReadOrCancel } // last two new

// aw_mcp_protocol — new exact mode on the existing decorator, not another codec.
pub fn decorate_exact_result(
    profile: ReceiptProfile, operation: OperationId, result: CallToolResult,
    host_timestamp: Option<u64>, ceiling: SerializedResultBytes,
) -> Result<CallToolResult>; // Error::Limit, never clip represented content

// aw_tools::toolset — existing caps; fill the descriptions at their source.
pub struct JobProfile {
    pub get_tail_default: usize, pub get_tail_max: usize,
    pub get_wait_max_ms: u64,
    pub read_page_default_bytes: usize, pub read_page_max_bytes: usize,
    pub read_wait_max_ms: u64, pub list_page_max: usize,
}
impl JobProfile {
    pub fn apply_to_schema(self, op: OperationId, parameters: &mut Value) -> Self;
    pub fn resolve_read_page(self, requested: Option<usize>)
        -> Result<RawPageBytes, ToolsetError>;
}
// aw_tools::filesystem::schema, unchanged. Use search::MAX_GREP_PATTERN.
pub struct SchemaCaps {
    pub text_write_bytes: usize, pub patch_bytes: usize,
    pub binary_data_bytes: usize, pub binary_edit_ranges: usize,
    pub binary_read_bytes: usize, pub binary_encoded_read_bytes: usize,
    pub read_line_limit: usize,
    pub grep_context_max: usize, pub grep_context_default: usize,
    pub parallel_reads: bool, pub typed_media: bool,
}
// aw_tools::toolset — new final check, existing descriptor and builders.
impl Descriptor {
    pub fn validate_advertised(&self) -> Result<(), ToolsetError>;
}
impl Toolset {
    pub fn filesystem_descriptor(&self, tool: Tool) -> Option<Descriptor>;
    pub fn describe_operation(
        &self, op: OperationId, parameters: serde_json::Value, host_description: &str,
    ) -> Result<Descriptor, ToolsetError>;
}
```

- Render via the existing typed receipt grammar. Hints never grant controls.
  Do not recommend Finish on an active scope or advise retry on uncertain
  work. An observation may be shortened by dropping hints, not by clipping
  facts. A handoff may fall back to the same complete ref/revision + no-rerun.
- Exact mode validates the whole MCP result, preserves typed blocks and stored
  timestamps, and adds the visible timestamp once. Fit the final serialized
  envelope, not text length. A caller may try smaller projections of the same
  snapshot, never another execution. Keep the ordinary lossy fitter for other
  results. Do not put MCP dependencies in `aw-tools`.
- Advertise optional `desc` first on Bash, PowerShell and Batch constructors.
  Share one single-line validator and schema. Derive `maxLength` from
  `ExecutionDescription::MAX_CHARS`; count Unicode scalar values
  (`str::chars().count()`), not UTF-8 bytes. Reject overlong input before
  admission, never truncate it. Static MCP tool titles remain unchanged.

  ```json
  {
    "desc": {
      "type": "string",
      "minLength": 1,
      "maxLength": 255,
      "description": "Tell the user what you want to accomplish and why. One short sentence, not the command."
    }
  }
  ```

- Toolset fills common field help and caps from existing `SchemaCaps`,
  `JobProfile`, `PageLimits` and parser constants. Distinguish encoded limits
  from raw bytes; grep's 1024-byte limit is not JSON Schema `maxLength` in
  characters. Preserve or narrow host limits, never invent unseen operations.
  Check titles, one-line descriptions, placeholders, field help and closed
  argument objects, including nested definitions and operation alternatives.
  The Batch tuple's args slot is deliberately polymorphic: validate it against
  the selected operation at admission; do not embed every schema in `batch`
  or close the slot as an empty object. Only local schema references; bound
  recursion. Use `request::Error::Detail` for a bounded,
  escaped unknown field name, never its value or a full decoder dump.

### 1.6 Filesystem routing

The broad grant was reopening a descendant on a separate mount during private
visibility checks. Resolve the entry through the selected pinned Unix grant.
Check its physical parent, name and object against every covering registry;
for the grant root itself use the parent observed when opening the root.
Keep per-grant recovery, exclusions, no-follow and no-cross-mount checks.
No additional permission or public API.

## 2. Dotlink consumer

Use the same published AW revision for the existing dependencies. Enable the
`aw-process/bubblewrap` feature for the Linux product. No dependency
on `aw-tools-adapter`, `aw-host`, SQLite or a private AW checkout. In the
sketches `shared: &SharedJobManager` is the existing AW manager; `self.jobs`
is the Dotlink session facade. Types such as `ProcessTerminal` are shown
without Dotlink's `Shared` import prefix where unambiguous.

### 2.1 Host policy and launch — H1 / R1

```rust
// src/mcp/tools/shell.rs — change the prepared value, not the policy.
impl ShellRuntime {
    pub(crate) async fn prepare_shell_command(
        &self, args: &ShellArgs, powershell: bool,
    ) -> anyhow::Result<(Launch, PathBuf, Option<[u8; 32]>)>;

    #[cfg(target_os = "linux")]
    fn sandbox_prefix(
        &self, shell: &PreparedExecutable, working_dir: &Path, guards: ShellGuards,
    ) -> anyhow::Result<(Command, Vec<(OsString, OsString)>)>;
}

// Direct Bash / PowerShell, after policy, dir, stdin and write-hint checks.
let mut command = direct_shell_command(shell, powershell, &working_dir, &args.command)?;
crate::credentials::hide_from_child(&mut command);
let launch = Launch::direct(command);

// Linux: finish the existing trusted option prefix and mount FD setup.
// Do not append the old `-- shell ...` to `command` as well.
crate::credentials::hide_from_child(&mut command);
let launch = Launch::bubblewrap(command, &[
    shell.path().as_os_str().to_owned(),
    "--noprofile".into(), "--norc".into(), "-c".into(), script.into(),
], env)?;
```

Move the credential scrub **before** sealing `Launch` on both paths. No
`command_mut()` escape hatch. Keep shell preflight and execution generation
comparison in Graph. Include `Launch::observer_binding()` in the Linux
sandbox runtime identity; do not merge request intent, runtime policy and
current `shell_guard_generation`. Recheck the original bindings on replay,
stdin and exposure. Reject missing required launcher support at setup.

```rust
// Existing mount policy. Only the Linux binder gets pinned capabilities.
let specs = aw_tools::sandbox::merge_mounts(declarations);
let mounts = prepare_shell_mounts(specs, access, protected, host)?;
let binding = mounts.runtime_binding()?;
// Inside prepare_shell_mounts: layout.prepare(specs, authorize_or_narrow, warn_or_skip)
```

Keep cache → profile → `DOTLINK_MOUNTS` → CLI precedence, whole-record
replacement by guest target, no fallback from a bad winner. Only shell grants
reach the shell; no new native file authority. Dotlink still owns protected
paths, command trust, CLI/config diagnostics, `--no-tunnel`, optional source
warnings, health output and Nix policy.

### 2.2 Admission, clock and cancellation — H1–H3

```rust
// src/jobs.rs — bind the existing kind before any exposure or execution.
// In JobHandle::admit_prepared_graph, under the current transition gate:
let graph = graph.with_description(description); // validated root desc
shared.admit_runtime(graph, plans, admission)?; // initially hidden
let kind = if authoritative { FiniteJobKind::Graph } else { FiniteJobKind::Process };
shared.set_finite_kind(&self.id, kind)?; // on failure discard this unstarted admission

// Each admitted Process has its own clock, not the age of the Graph.
struct JobEntry {
    process_clocks: HashMap<usize, (TokioInstant, u64)>,
    // ...
}
fn deadline_advice(deadline: TokioInstant, timeout_secs: u64, now: TokioInstant) -> Option<String>;

#[derive(Clone)]
struct JobCancel {
    token: CancellationToken,
    first: Arc<OnceLock<CancelOrigin>>,
}
impl JobCancel {
    fn cancel_as(&self, who: CancelOrigin) {
        self.first.get_or_init(|| who);
        self.token.cancel();
    }
    fn origin(&self) -> Option<CancelOrigin> { self.first.get().copied() }
    fn cancel(&self) { self.cancel_as(CancelOrigin::Caller) }
    fn is_cancelled(&self) -> bool { self.token.is_cancelled() }
    fn cancelled(&self) -> impl Future<Output = ()> + '_ { self.token.cancelled() }
}
```

`Caller` after authorized revision-fenced cancellation; `Connector` on
connector shutdown. The latch is shared by clones. Pass listeners a future
or a child token, not a means of cancelling the parent around the latch.
`None` never defaults to Caller. If the command wins the race, the requester
is diagnostic context, not `stopped_by`.

```rust
// src/mcp/tools/shell.rs — ShellJobRun.command becomes launch: Launch.
// Inside the same run_shell_job_inner, standalone and Graph.
let [out, err] = job.begin_spool_writers().ok_or_else(writers_closed)?;
let deadline = Instant::now().checked_add(Duration::from_secs(timeout_secs))
    .ok_or_else(invalid_duration)?;
job.mark_node_launched(coordinate, deadline, timeout_secs)?; // Start checkpoint, not OS proof
let check = job.cancel.clone();
let wake = job.cancel.clone();
let options = SpawnOptions {
    stdin_open: stdin_text.is_some() || interactive,
    stdout: Some(Box::new(SharedProcessOutputSink::new(
        shared_writers.stdout, out, job.clone(),
    ))),
    stderr: Some(Box::new(SharedProcessOutputSink::new(
        shared_writers.stderr, err, job.clone(),
    ))),
    event_sink: Some(lifecycle.clone()),
    control: Some(SpawnControl::new(deadline,
        move || check.is_cancelled(), async move { wake.cancelled().await })),
};
let mut process = match Process::spawn_prepared(
    launch, options, ContainmentRequirement::BestAvailable,
).await {
    Ok(process) => process,
    Err(e) => return Self::spawn_error_completion(e, &job, coordinate, result_context),
};
// Existing bounded initial writes, BrokenPipe handling and stdin bridge.
let remaining = deadline.saturating_duration_since(Instant::now());
let result = match receiver {
    Some(rx) => process.wait_interactive(job.cancel.cancelled(), remaining, rx).await,
    None => process.wait(job.cancel.cancelled(), remaining).await,
};
job.retire_process_input(coordinate);
let (stdout, stderr) = Self::process_stream_summaries(&job, coordinate, false);
Self::completion_from_terminal(result.terminal, stdout, stderr, None,
                               job.cancel.origin(), result_context)
```

The snippets elide error plumbing: preserve existing explicit writer closure
and no-launch settlement on every proven pre-Start refusal. After Start use
`error.proves_no_start()`; no synthetic `ProcessTerminal` for a proven refusal.
`Error::Io` alone is **not** no-start evidence. Uncertain setup retains unknown
outcome, request and any output; no automatic retry. A cancellation or deadline
before spawn says “not started”, not “killed”. The lifecycle owner, not a node,
seals registration. Keep the existing `stop_with` path for stdin/runtime errors.

- Effective timeout = profile default/ceiling narrowed by the capped runtime
  to 1500 s (35 min horizon minus 10 min reporting reserve), then by requested
  `timeout_secs`. Uncapped mode has no turn advice; keep its profile ceiling.
- Caller window and `background` select response disposition only. Queue age
  does not consume the execution budget. `timeout_note` states the actual
  seconds, suggests an increase **only below the ceiling**, otherwise suggests
  smaller work or checkpointing. Never suggest background as a timeout fix.

### 2.3 One completion and one committed status — A1 / H4

```rust
// src/mcp/tools/shell.rs — use the returned terminal unchanged.
fn completion_from_terminal(
    terminal: ProcessTerminal, stdout: StreamSummary, stderr: StreamSummary,
    runtime_error: Option<String>, requester: Option<CancelOrigin>,
    context: JobResultContext,
) -> JobCompletion;

// Inside: decide host status from terminal.stop_reason(), NOT stop.reason.
let status = terminal.shell_status();
let success = status.primary == Primary::Ok;
// Preserve terminal, optional requester, retained counts and diagnostic detail.
// Do not synthesize a new terminal from Status or StreamSummary.

// src/jobs.rs and src/mcp/tools/graph.rs, under the original transition gate.
// For a Graph shell node, append terminal.compact_result() to Result and
// close that node's writers first. No extra Result stream on a Process root.
let committed = shared.settle_process_with_status(id, ProcessSettlement {
    coordinate,
    expected: NodeState::Running { sequence: running },
    terminal,
    status: terminal.shell_status(),
    sequence: next_sequence,
}, persist)?;
```

Preserve existing `settle_unlaunched` for eligible unstarted nodes and
`settle` for a Running checkpoint with proven no process. Unknown journal
outcome stays unknown; do not overwrite it with a successful local preview.
Use `committed` in the existing dependency and host completion paths. Native
nodes still use AW filesystem status. Keep the serialized Graph write guard.

### 2.4 Handoff, replay and live Jobs — A2 / H2

```rust
// src/mcp/tools/jobs.rs — generalize the existing Batch-only helpers.
fn bounded_job_handoff(
    machine: &LocalMachine, operation: OperationId, reference: &JobRef,
    budget: Option<usize>,
) -> CallToolResult;
fn bounded_cached_job_handoff(
    machine: &LocalMachine, operation: OperationId, reference: &JobRef,
    cached: CallToolResult, budget: Option<usize>,
) -> CallToolResult;

// src/jobs.rs — immutable Job id plus first handoff revision for either cache.
struct JobEntry {
    id: String,
    handoff_revision: Option<u64>,
    // ...
}
struct RequestReceipt {
    operation: OperationId,
    ts: u64,
    handoff: Option<Box<CallToolResult>>,
}

// src/mcp/tools/shell.rs — pass the actual Bash/Pwsh/Powershell operation.
// Batch uses OperationId::Batch. Existing disposition, not a second job.
match handoff {
    JobHandoff::Synchronous => CallToolResponse::Complete(fitted_original),
    JobHandoff::Compatibility(None) =>
        bounded_job_handoff(self, operation, &reference, budget).into(),
    JobHandoff::Compatibility(Some(cached)) =>
        bounded_cached_job_handoff(self, operation, &reference,
                                   cached, budget).into(),
    JobHandoff::NativeTask(task) => CallToolResponse::Task(CreateTaskResult::new(task)),
}
```

`standalone_handoff_fitted` uses the current AW full handoff then complete
`Receipt::Handoff` fallback. Fit the actual operation, including its timestamp.
Preserve ref, **original revision** and timestamp as typed fields in the
in-memory Job and receipt for a narrower replay; do not rebuild a
cached outcome from a later Job snapshot. Reuse `resume_request`,
`bind_job_receipt`, `bind_request_receipt` and hosted control replay checks.
If the minimal receipt cannot fit, return a bounded recovery error, not an
invented new Job. A hidden or revoked source cannot be redisclosed. These
receipts do not promise cross-process redelivery exclusion.

```rust
// src/jobs.rs — public get path. Only host adapters change.
impl JobManager {
    async fn standalone_get(&self, id: &str, node: Option<usize>,
        rev: Option<u64>, wait_ms: u64, fits: impl Fn(&str) -> bool) -> JobResult<String>;
    fn standalone_process_tail_fitted(&self, id: &str, node: Option<usize>,
        requested: Option<usize>, status: String,
        fits: impl Fn(&str) -> bool) -> JobResult<String>;
}

// Same final observation on immediate return, settlement and wait expiry.
let job = shared.observe_job(&reference)?;
let advice = if turn_advice && job.running_process() && !entry.cancel.is_cancelled() {
    entry.process_clocks.get(&coordinate)
        .and_then(|&(at, secs)| deadline_advice(at, secs, TokioInstant::now()))
} else { None };

// src/mcp/tools/jobs.rs — get renders facts and advice, then fits optional tails.
let status = self.jobs.standalone_get(id, node, args.rev, wait_ms, fits).await?;
let text = self.jobs.standalone_process_tail_fitted(id, node, args.tail, status, fits)?;
```

- Emit facts and host attribution first. Keep the byte boundary before
  optional hints and description; omit the suffix if the final get or list
  page with cursor does not fit. Never parse the rendered row.
- Keep the notify-before-recheck loop. An output event, revision change or
  sibling exit is not settlement. `rev` on get is a status token, not a new
  wait condition. Recheck after timeout; never return a stale pre-wait note.
- Only use admitted timing for a selected running Process. For a Graph root,
  absent exact node clock, non-shell node, cancellation, ambiguous, terminal
  or uncapped status: no note. Keep current last-fifth threshold capped at
  300 seconds. No note on list/read/control. Prioritize facts and advice
  over optional tails. A closed tail without proven EOF says capture incomplete.
- `jobs_list` keeps its opaque cursor, owner-visible unacked bytes and, where
  authorized, `shared.spool_usage()?`. No raw output from list. Get tails use
  `process_tail_for_owner`, 512 raw bytes combined by default, 1024 maximum,
  0 disables. Neither list nor get records credit. A moving selection requires
  a fresh observation or a status-only reply, not inconsistent facts.
- Running handoff: same ref → `jobs_get`, `jobs_read`, optional `jobs_cancel`;
  terminal with output: `jobs_read` then `jobs_ack`. No automatic Finish.
  Suppress unavailable actions and distinguish cancellation request from stop.

### 2.5 Read, credit and ACK — A2 / H4

```rust
// src/jobs.rs — extend existing JobOutputPage and borrow the encoded chunk.
struct JobOutputPage<'a> {
    job_id: &'a str, node: Option<usize>, stream: &'static str,
    offset: u64, next_offset: u64, stored_bytes: u64, total_bytes: Option<u64>,
    complete: bool, truncated: bool, released: bool,
    drain_incomplete: bool, capture_error: bool,
    encoding: &'static str, data: &'a str,
}
fn fit_shared_output_page(
    id: &str, node: Option<usize>, stream: JobOutputStream, page: &OutputPage,
    base64: bool, ceiling: SerializedResultBytes,
) -> Result<(CallToolResult, usize)>;

// src/mcp/tools/jobs.rs + src/jobs.rs — existing authorized selection;
// Graph root Result stays a synthesized aggregate, not a node spool.
let raw = dotlink_job_profile(max_output_bytes).resolve_read_page(args.limit)?;
let position = if offset < 0 { OutputPosition::Tail(offset.unsigned_abs()) }
               else { OutputPosition::Absolute(offset as u64) };
let owner = shared.job_output_owner(id)?;
let (page, range) = shared.stage_output_page_for_owner(
    id, coordinate, stream, owner, position, raw.get(),
)?;
// Inside: page.fit with borrowed JobOutputPage, exact_page and one timestamp.
let (reply, represented) = fit_shared_output_page(id, node, selected, &page, base64, ceiling)?;
// Recheck product authority. No later clipping or second timestamp.
shared.credit_staged_output(id, range, represented)?;
return Ok(reply);
```

`read_node_wait` returns the complete fitted result, not a string that can
later be clipped. Keep existing
wait/readiness rules. Tail reads are immediate, not waitable. A negative
offset resolves to the actual absolute start; only a delivered contiguous
prefix grants Through credit. `jobs_get` previews are never `jobs_read`.
A previously released page is not proof of EOF. Do not reconstruct an exact
producer total from an ACK watermark. Preserve typed media on other routes.

```rust
// Existing product facade resolves the default stream, authenticates the
// remote Start and owns redelivery checks. These are the underlying calls.
let (mode, applied) = match args.offset {
    Some(n) => (AckMode::Through(n), shared.acknowledge_delivered_output(
        id, coordinate, selected_stream, owner, n)),
    None => (AckMode::Finish, shared.finish_output_for_owner(
        id, node, optional_stream, owner)),
};
let (ack, cleanup_pending) = match applied {
    Ok(ack) => (ack, false),
    Err(SharedError::OutputAckCommitted(ack)) => (ack, true),
    Err(e) => return Err(e.into()),
};
let text = render_output_ack(&reference, mode, ack, budget)?;
// Retain committed outcome even on physical cleanup or projection failure.
```

No Through on synthesized Graph-root Result; use an exact node. No
stream-specific Graph-root Finish. Finish only a known terminal scope, never
an unknown effect. Report cleanup pending separately. Job ACK cannot release
a Task's independent retention. Existing `standalone_send_process_input_checked`
and `standalone_cancel_checked` keep revision, authority and replay checks.

### 2.6 Response and lifecycle projection — H3–H4

```rust
// src/jobs.rs — local projection functions. No new wire owner.
fn signal_token(number: i32) -> String {
    aw_platform::signal_name(number).map(str::to_owned)
        .unwrap_or_else(|| number.to_string())
}
fn product_stopped_by(completion: &JobCompletion) -> Option<&'static str>;
fn with_termination(payload: serde_json::Value, completion: &JobCompletion)
    -> serde_json::Value;
fn process_lifecycle_message(id: &str, completion: &JobCompletion) -> Option<String>;

// One instance per concrete execution. Full result and abandonment share
// this best-effort once gate; raw attempts are never final log lines.
struct LifecycleLine {
    id: String, log: LogConfig, sent: AtomicBool, runtime: tokio::runtime::Handle,
}
// ExecutionEventSink::record handles ProcessAbandoned; finish handles normal
// settlement. Both call emit, which schedules the single line off the worker.
lifecycle.finish(&completion);
```

Use the normal nonblocking logging path. Clean exits stay quiet. A supported
`stopped_by` is `timeout`, `failed`, `cancel` or `shutdown` from the proven
command stop and known provenance. No requester? Do not invent one. Unclaimed
signal: name or decimal string and “sender unknown”, never `from=outside`.
Keep success, `sandboxed`, `network`, page `complete` and other meaningful
false values. Omit absent facts, empty stdout/stderr, inactive event flags
and nulls. Keep empty page `data` when required by the page grammar.

Examples below are **selected fields**, not release evidence. JSON is
the tool content, without its MCP envelope or separate timestamp block.

```json
{"status":"completed","success":false,"exit_code":0,"tree":"leftovers","output_complete":true}
```

```json
{"status":"completed","success":false,"signal":"SIGTERM","tree":"unknown","output_complete":true}
```

```json
{"job_id":"example","node":1,"stream":"stdout","offset":0,"next_offset":6,"stored_bytes":6,"complete":true,"drain_incomplete":true,"truncated":false,"released":false,"encoding":"utf8_lossy","data":"prefix"}
```

Here `complete` means end of **available retained bytes**. No `total_bytes`:
stdout never reached EOF. A normal EOF with retention truncation can instead
have `total_bytes > stored_bytes`. Report independent `stdout_drain_incomplete`,
`stderr_drain_incomplete`, capture error and cleanup facts in rich results.
`exit 137` has `exit_code:137` and no signal. `tree` maps `Empty` to omission,
`Live` to `leftovers` and `Unknown` to `unknown`. Keep compact AW Job/Graph
text factual; no JSON parsing to derive dependencies. Preserve typed failure
facts in synchronous, internal-error and native Task results. Do not add a
Task ID, grant or wider Task reader to obtain missing facts.

```text
j:example bash settled rev=4 outcome=fail exit=0 occupancy=live out=0 err=0
j:graph/n:2 bash settled rev=7 outcome=fail exit=0 occupancy=live out=0 err=0
end=0 id=example tree=leftovers
id=example/n:2 end=cancel requester=caller cleanup=failed
id=example end=signal signal=SIGTERM
id=example end=abandoned cleanup=unknown
```

### 2.7 Discovery and native filesystem — A3 / H1

```rust
// src/mcp/tools/shared_native.rs — existing shared builder, final new check.
let catalog = Toolset::builder()
    .filesystem(caps(max_read, max_write)?)
    .jobs(dotlink_job_profile(max_output_bytes))
    .receipts(receipt_profile())
    .build()?;
let fs = catalog.filesystem_descriptor(core).ok_or_else(disabled_tool)?;
fs.validate_advertised()?;
// For host routes, after with_profile_limits / Graph and capability filtering:
let descriptor = catalog.describe_operation(op, parameters, &host_description)?;
descriptor.validate_advertised()?;
// Install exactly these checked parameters, title and description.
```

Both `ShellCallArgs` and `GraphArgs` map `desc` to Rust
`description: Option<ExecutionDescription>`. Accept legacy `title` only as
an input alias; reject both names together. Advertise only `desc`.

Use `ToolText::argument` or field docs for host semantics. Dotlink supplies
`dir`, `stdin`, `writes`, shell-specific `interactive`, `background`,
actual platform containment, `server & wait` vs `Wait-Process`, effective
seconds and per-stream preview caps. AW supplies shared Job fields, units,
limits, filesystem descriptions and typed tuple grammar. Keep the host's
`receipt_profile()` with `checkpoint_minutes: None`. Narrow `jobs_send` to
`auto` in discovery, matching the actual standalone implementation.

```text
bash | pwsh | powershell  (only the selected, authorized constructor)
  { desc?, command, dir?, stdin?, timeout_secs?, max_output_bytes?, writes?,
    interactive?, background? }
batch       { desc?, ops: [[tool, args, condition?], ...], background? }
jobs_list   { cursor?, limit? }
jobs_get    { ref, rev?, wait_ms?, tail? }
jobs_read   { ref, view?: stdout|stderr|result, offset?: i64, limit?,
              encoding?: text|base64, wait_ms? }
jobs_ack    { ref, view?, offset?: u64 }  // omitted offset = explicit Finish
jobs_send   { ref, rev?, mode?: auto, input: {text} | {eof:true} }
jobs_cancel { ref, rev? }                 // Job root, not arbitrary node
```

Keep opaque `j:<handle>` and `/n:<coordinate>` refs. Batch ops exclude nested
constructors' `background` and `desc` (including its alias). Validate before the transport narrows
waits: maximum 30,000 ms, no wait with a negative offset, raw read default
min(256 KiB, effective cap), stdin send max 64 KiB. Unknown-field errors may
name the field, never reflect values. Reuse `projected_tool`,
`canonicalize_router` and `apply_operation_metadata`; remove duplicate limit
patches only where the final descriptor already supplies the same behavior.

```rust
// src/mcp/shared_fs.rs — current route; no fallback or new grant API.
let grant = PreparedGrant::new(GrantSpec { path, read, write }, private);
// Build grants from explicit roots plus the Unix / entry when authorized.
let set = CapabilitySet::open_prepared_with_exclusions(
    &access.base_dir, grants, exclusions(access, protected),
).map_err(scoped)?;
set.reconcile_private_artifacts().map_err(scoped)?;
```

The explicit anchor reached AW in both cases. The Unix fix in §1.6 passed
the scoped, unrestricted and same-mount controls in local paired stdio runs.

### 2.8 Acceptance, not another Rust API — H5

- AW: shared Process/Graph fixtures for inner signal vs numeric exit, teardown
  race, cleanup failure plus leader fallback, bounded drain vs actual I/O
  failure, first cause and Drop. Dependents see `Fail` on proven leftovers.
- Dotlink: repeat paired MCP binary journeys, direct **and actual** Bubblewrap,
  through synchronous, background and Batch paths. Include the six-byte page,
  exact decorated fit, contiguous ACK, independent Task retention, dropped
  reply, deadline on wait expiry, overlapping grants and final `tools/list`.
- Adapt `shell_lifetime` and `lifecycle_line`; test genuine submitting-worker
  retirement vs host death and inherited SIGCHLD. Restore Linux mode comparison
  and macOS Clippy; exercise Darwin cleanup and Windows clean/leftover/
  interrupted Job settling natively. Keep five binary/checksum pairs and
  same-artifact installer checks. No release based only on cross builds.
- Review the Linux evidence channel and target packaging before accepting R1.
  If the guest can impersonate the reporter, no trustworthy inner verdict has
  been established. Fail closed, do not ship an inference-based substitute.
