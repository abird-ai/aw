# Embedding AW without duplicating its contracts

**AW implementation; downstream adoption separate.** [Plan](README.md) ·
[Work](TODO.md#consumer-apis) · [SDK](../../docs/SDK.md#preflight-exact-results-and-requests) ·
[Finite Jobs](../../docs/SDK.md#embed-finite-jobs-without-an-agent)

Two different boundaries drive the design. A mandatory receipt must fit
**before** approval. A pageable read earns credit **after** its final
representation fits. Neither operation should have to guess a byte reserve.

- [Platform](https://github.com/abird-ai/abird-platform/blob/f7e03358/.agents/plans/2026-w53-repository-tool-batches/PLATFORM.md)
  has an unused kernel projection. Its planned controller owns the operation,
  source authority, exact provider request, reservations and recovery.
- [Dotlink](https://github.com/abird-ai/dotlink/blob/6df23fac/src/mcp/tools/jobs.rs)
  runs AW filesystem, Process, Graph and Job code. It owns its MCP routes,
  capabilities, replay identity, transport deadlines and spool lifetime.

Let the host supply the decision or representation that varies. Return the
facts it would otherwise have to infer. Parsing, sizing and naming a target
never grant authority.

| Need | Import | Not required |
| --- | --- | --- |
| Admit a model attempt or review a Tool | `aw_agent_core` | HTTP, Store, MCP |
| Parse finite Job arguments | `aw_control::job_contracts` | Agent, JobManager, transport |
| Select, wait for and project retained bytes | `aw_tools::filesystem::job_manager` | Agent, MCP |
| Decorate a result | `aw_mcp_protocol` | Agent, server, wall clock |
| Capture a command or attach a Job writer | `aw_process` | Agent, Tools adapter |
| Inspect admitted text or check a mutation | `aw_tools` | Agent, ambient paths |

Signatures summarize the public API; examples include host-local functions. Fields are private unless shown. `Result<T>` uses
the owning crate's error. No new driver, wire version, persisted token,
implicit feature upgrade or application framework.

## A. Exact receipts before effects

### Core approval

[Dispatch](../../../crates/aw-agent-core/src/agent/services/dispatch.rs)
supplies the per-call allowance to the same registered approval object.
The pure sizing check is not a second approval delegate.

```rust
// aw_agent_core
pub struct ApprovalRequest<'a> { /* Core constructs */ }
impl<'a> ApprovalRequest<'a> {
    pub fn invocation(&self) -> &'a InvocationContext;
    pub fn owner(&self) -> &'a AgentExecutionBinding;
    pub fn call(&self) -> &'a ToolCall;
    pub fn binding(&self) -> &'a ToolBindingSnapshot;
    pub fn result_budget(&self, ceiling: usize) -> Result<usize>;
    pub fn extended_result_budget(&self, ceiling: usize) -> Result<usize>;
}

// Default on NativeToolApproval; approve and execute_approved stay required.
fn check_receipt(&self, request: ApprovalRequest<'_>) -> Result<()> { Ok(()) }

impl ToolOutput {
    pub fn fits_budget(&self, budget: usize) -> bool;
    pub fn require_exact(&self, budget: usize) -> Result<()>;
}
```

- Share `ToolContext`'s clamp over Core's actual fair share and registration
  ceiling. Extended never raises the registered allowance. No change to grant
  identity, context literals or journal entries.
- After group validation and live grant checks, call `check_receipt` on the
  effective call immediately before `approve`. No I/O, reservation, prompt
  or effect. Failure stops before this approval and intent; it cannot undo
  payment or earlier effects. The default check cannot approve anything.
- Keep approval, revalidation, acknowledged intent, consumed `NativeToolCall`
  and effect entry in their original order, also for resident dispatch.
- `fits_budget`: factual **and** model projection fit.
  `require_exact` runs `validate_with_limit`, refuses `truncated` and requires
  that same fit. Config for an invalid allowance, Limit for incomplete or
  oversized output. A complete error can fit. Neither method mutates.
  `bounded` still permits clipping. Fit is not application-level success.

A patch Tool bounds every possible encoded outcome, including path escaping.
Use the same function in the check and at effect entry:

```rust
let budget = request.result_budget(MAX_PATCH_RECEIPT)?;
check_patch_receipt_bound(&request.call().arguments, budget)?;

// Later, on the original approved Tool:
let ctx = call.into_approved_context(self, arguments)?;
let budget = ctx.result_budget(MAX_PATCH_RECEIPT)?;
check_patch_receipt_bound(arguments, budget)?;
ctx.check_cancellation()?;
// Revalidate the source and approval at publication.
```

A sample success message is not an upper bound. Refuse before mutation if a
mandatory receipt cannot fit. Check `actual.require_exact(budget)?` before
returning it. Unexpected failure after mutation preserves the original effect
evidence for reconciliation; never imply non-execution.

### MCP projection

Bind decoration inputs once per result, not once per size probe.
Keep [the existing functions](../../../crates/aw-mcp-protocol/src/lib.rs)
and share their implementation.

```rust
// aw_mcp_protocol
pub struct ResultProjection { /* receipt policy, operation, time, ceiling */ }
impl ResultProjection {
    pub fn new(profile: ReceiptProfile, operation: OperationId,
               timestamp: Option<u64>, ceiling: SerializedResultBytes) -> Self;
    pub fn exact(&self, result: CallToolResult) -> Result<CallToolResult>;
    pub fn try_exact(&self, result: CallToolResult) -> Result<Option<CallToolResult>>;
    pub fn fit(&self, result: CallToolResult) -> Result<CallToolResult>;
}
```

- `exact` = `decorate_exact_result`. `try_exact` returns `Ok(None)` **only**
  when an otherwise valid candidate exceeds the final ceiling. Missing time,
  malformed content and metadata limits remain errors. Distinguish these
  inside the projector; don't match strings or catch every `Limit`.
- `fit` = `decorate_and_fit_complete_result` for explicitly clippable text.
  Never use it for an exact handoff, mutation receipt or credited range.
  No second fit in the router. Stored replay time wins.
- For stdin, preflight a complete minimal acknowledgement before delivery.
  Retain it; on confirmed success prefer the exact rich receipt if it fits.
  On uncertainty report uncertainty, not the prepared success. The outer
  transport supplies its actual inner ceiling. Projection isn't a network ACK.

```rust
let fallback = projection.exact(minimal_ack(&input))?;
match deliver_once(input).await {
    Confirmed(receipt) => Ok(projection.try_exact(rich_ack(receipt))?.unwrap_or(fallback)),
    Uncertain(evidence) => reconcile(evidence),
    Refused(reason) => refuse(reason),
}
```

Only a size miss selects the fallback. Keep the committed receipt even if
rendering the richer result fails; a rendering error never retries stdin.

## B. Finite Jobs without an Agent

### One grammar, two surfaces

[Control](../../../crates/aw-control/src/job_contracts.rs) exposes `FiniteJobs`
under `wire`. Use `JobMethod::parse` and `params_schema` for the mixed
Agent/Turn/Job surface. The finite parser rejects unrelated fields.

```rust
// aw_control::job_contracts
impl JobLimits {
    pub fn validate(self) -> Result<(), ValidationError>; // expose existing check
}
pub struct FiniteJobs { /* validated limits and input targets */ }
impl FiniteJobs {
    pub fn new(limits: JobLimits) -> Result<Self, ValidationError>;
    pub fn with_node_input(self) -> Self;
    pub fn schema(self, method: JobMethod) -> Result<Value, ValidationError>;
    pub fn parse<'a>(&self, method: JobMethod, args: &'a Value)
        -> Result<JobParams<'a>, ValidationError>;
}

// aw_tools::toolset; opt-in job-wire = ["read", "aw-control/wire"]
impl JobProfile {
    pub fn limits(self) -> Result<JobLimits, ToolsetError>;
    pub fn finite(self) -> Result<FiniteJobs, ToolsetError>;
}
```

Share one field grammar and limits implementation. Reuse borrowed `JobParams`,
`JobInput`, `Offset`, `JobView` and `Encoding`. No second set of six serde
structs. `limits` maps maxima only; defaults stay in the checked `JobProfile`.
`finite` constructs the root-input surface. Use that same profile for
`apply_to_schema`, descriptions and runtime defaults. Validate both domains:
`JobProfile::validate` permits a 64 KiB tail and 300 s wait; `JobLimits::MAX`
permits 1 KiB and 30 s. Reject incompatible profiles, don't silently clamp.
A host may explicitly narrow first. Use the returned profile if the published
schema is tighter. No `schemars` requirement.

| Method | Finite input after bounded, duplicate-safe frame decode |
| --- | --- |
| List | Optional opaque `cursor` and `limit` only. Host owns order and cursor generation. |
| Get | Explicit local `ref`; optional positive `rev`, `wait_ms`, combined `tail`. Zero tail disables it. No `after`. |
| Read | Explicit local `ref`; optional `view` (result/stdout/stderr), `offset`, `limit`, `encoding`, `wait_ms`. No history cursor/filter. |
| Ack | Explicit local `ref`, optional stream. Missing `offset` = Finish; unsigned including zero = Through; null is invalid. |
| Send | Explicit Process root, optional positive `rev` and exactly one bounded `{text}` or `{eof:true}`. Node syntax only with `with_node_input`; owner verifies live interactivity. |
| Cancel | Explicit root and optional positive `rev`. Never a node, Actor or Session. |

Use `JobRef::parse_parts` for local syntax and exclude `SourceJobRef` handles.
No contextual `.`, Agent path or Turn prefix. With a positive wait, `Get`
waits for settlement without `rev` and for a change with it. Reads default
to offset zero, text and no wait. Use the existing optional-field rules except where the
table requires presence or excludes null. Reject unknown fields. Bind original
arguments for authenticated replay. Dotlink may accept omitted or explicit
`mode: "auto"` at its compatibility boundary before canonical parsing. No queue,
steer or interrupt. Preserve Dotlink's signed read offset range and explicit
encoding rules at ingress. Never treat null as permission to Finish.

### Resolve once, wait on facts

[FiniteJobRead](../../../crates/aw-tools/src/filesystem/job_manager/finite_read.rs)
lives with JobManager (`batch,durable`); the adapter re-exports it.
`TryFrom<JobParams<'a>> for FiniteJobRead<'a>` under `job-wire` returns
`ToolsetError::Invalid` for non-Read, history controls or unsupported views. Direct construction still requires the same range checks. Preserve full `u64`
absolute offsets and use `unsigned_abs` for negative tails, including `i64::MIN`.
Apply `JobProfile::resolve_read_page` to the optional raw limit. Reject a
nonzero tail wait **before** narrowing to transport time remaining.

```rust
// aw_tools::filesystem::job_manager; batch + durable
pub enum ShellNodeDefault { Result, Stdout }
pub enum ReadTarget<'a> { Stream(RetainedStream<'a>), Graph(GraphResult<'a>) }

impl JobManager {
    pub fn resolve_read<'a>(&'a self, reference: &'a JobRef,
        view: Option<OutputStream>, shell_node: ShellNodeDefault)
        -> Result<ReadTarget<'a>, Error>;
}

impl GraphResult<'_> {
    #[cfg(feature = "async")]
    pub async fn wait(&self) -> Result<(), Error>;
    pub fn render(&self, max_bytes: usize) -> Result<Option<String>, Error>;
}

impl<'a> RetainedStream<'a> {
    pub fn coordinate(&self) -> usize;
    pub fn stream(&self) -> OutputStream;
    pub fn ready(&self, offset: u64) -> Result<bool, Error>;
    #[cfg(feature = "async")]
    pub async fn wait_for(&self, offset: u64) -> Result<(), Error>;
    pub fn stage(&self, owner: OutputOwner, position: OutputPosition,
                 limit: RawPageBytes) -> Result<StagedPage<'a>, Error>;
}
```

- Authorize before lookup. Bind `FiniteJobKind` at original admission. An
  untyped restore is `InvalidPlans`; never guess from node count. Check node
  coordinates before conversion/indexing. Pin the exposed plan allocation
  as in `ConsumerOutputNode`. Compare it under the manager guard **when
  acquiring** a watch, snapshot or spool, not in a preceding ID lookup.
  A missing/replaced admission cannot satisfy a pending read. No lock across
  await or host projection.
- Omitted view: Process root → stdout; native node → result; explicit shell
  node → caller's default (AW result, Dotlink stdout). Explicit legal views
  win. Native nodes reject pipe views. Graph root, even one node, is only
  a synthesized result. Share `render_graph_result` with identity checks on
  each contributing spool. `Busy` before terminal, `ReplayUnknown` if fenced,
  `None` when not representable in full. Keep host paging of that result.
  No raw credit or Through-ACK for aggregates.
- `ready` means re-read now: bytes past the offset, truncation, spool failure,
  writer finish, release, terminal node (including skipped without a stream)
  or terminal Job. A failed spool refuses staging even while its pipe drains.
  An unattached live stream waits. Never mistake unrelated revisions for
  bytes, or absence, timeout or journal uncertainty for EOF. When otherwise
  waiting, a fenced journal returns `ReplayUnknown`.
- `wait_for` subscribes to the original Job **before** checking, then
  rechecks on invalidation. No clock, busy polling or background task.
  The caller races its deadline, cancellation and grant loss; on timeout
  inspect the original state once. Revalidate before staging and disclosure.
  Host-only legacy completion signals stay with the host. For status waits
  use `poll_snapshot`, not stream readiness. Without `async`, `ready` is
  still available to hosts with their own notification source.

```rust
let jobs = profile.finite()?.with_node_input();
let schema = jobs.schema(JobMethod::Read)?; // publish once at registration
// In the handler, after the host's wire checks:
let read = FiniteJobRead::try_from(jobs.parse(JobMethod::Read, args)?)?;
let reference = JobRef::parse(read.reference)?;
let grant = authorize_read(&reference)?;
let stream = match manager.resolve_read(&reference, read.view, ShellNodeDefault::Stdout)? {
    ReadTarget::Graph(graph) => return page_graph(graph, read, grant),
    ReadTarget::Stream(stream) => stream,
};
```

Retain the grant and reference through the optional wait and final projection.
The host still decides how to identify a legacy shell owner before this path.

### Carry credit with the selected result

Compose [private staging](../../../crates/aw-tools/src/filesystem/job_manager.rs)
and [page fitting](../../../crates/aw-tools/src/filesystem/job_manager/output_page.rs)
without asking the caller to pass the Job ID, owner or byte count back.

```rust
// No reference to unselected payload, nor the full page's next_offset.
pub struct OutputFacts {
    pub offset: u64,
    pub observed_bytes: u64,
    pub retained_bytes: u64,
    pub writer_finished: bool,
    pub truncated: bool,
    pub source: OutputSource,
}
impl OutputFacts {
    pub fn exact_total(&self) -> Option<u64>;
    pub fn capture(&self) -> Option<StreamCapture>;
}

#[must_use]
pub struct StagedPage<'a> { /* manager, original id, page and staged range */ }
#[must_use]
pub struct PendingDelivery<'a, T> { /* same range, represented bytes, T */ }

impl<'a> StagedPage<'a> {
    pub fn fit<T, E>(self, encoding: JobReadEncoding,
        project: impl FnMut(&OutputFacts, OutputChunk<'_>) -> Result<Option<T>, E>)
        -> Result<Option<PendingDelivery<'a, T>>, E>;
}
impl<T> PendingDelivery<'_, T> {
    pub fn commit(self) -> Result<T, Error>;
}
```

Dotlink's retained-stream path, after resolving the selected view:

```rust
grant.check_current()?;
let staged = stream.stage(owner, read.position, profile.resolve_read_page(read.limit)?)?;
let delivery = staged.fit(read.encoding, |facts, chunk| {
    projection.try_exact(render_mcp_page(facts, chunk)?)
})?.ok_or(NoRoom)?;

// Final host publication gate. Return this result unchanged.
grant.with_current_access(|| delivery.commit())
```

- Borrow one metadata snapshot across probes. Share `OutputPage`'s total
  and capture logic. Use `chunk.data` as encoded, `chunk.next_offset` as
  the continuation and `chunk.retained_complete` only for retained coverage.
  The trusted pure renderer must represent **exactly** the supplied chunk.
  `None` means size only; an error aborts. Try the whole page first (a final
  page may omit continuation metadata). Partial-prefix fit must be monotone
  on the encoding's valid boundaries. Don't apply binary search to arbitrary
  lossy tails, summaries or non-monotone envelopes.
- Use `stage_output_page_for_owner` → `OutputPage::fit` → `credit_staged_output`.
  The selected result moves out only on commit. No Clone, serialization,
  mutable access or second projection of the pending value. If transport
  framing affects fit, project to the final frame as `T` before committing.
  On drop before commit, no fit, error, stale owner or a closed gate, grant
  no new credit. A disconnect after commit cannot undo it.
  Keep the lower-level APIs for custom projection and non-crediting reads.
- Credit the selected **raw** prefix at the original offset, never encoded
  length. Only a real empty page can represent zero. No gap bridging, ACK,
  release or inference of peer receipt. Preserve separate consumer enrollment
  via `deliver_output_to_consumer`. Do not substitute the Job owner's lease.
- Keep `observed_bytes`, `retained_bytes`, `writer_finished`, `exact_total()`
  and `capture()` distinct. A drained pipe can be truncated. A finished writer
  need not prove EOF. Dotlink's optional `total_bytes` takes `exact_total()`.
  Legacy streams without an AW owner keep their fence.

**ACK is a separate authorized control**, not a method on a read handle.
Under the original host replay and admission fence:

- Through → resolve the same retained stream and call
  `acknowledge_delivered_output`. Even zero needs delivery evidence. A tail
  past a gap may be returned successfully but cannot advance the prefix.
- Finish → `finish_output_for_owner` for **known terminal** owned output.
  An omitted view means all streams in scope, not the default read view.
  Graph root Finish forbids a view. This intentionally discards unread bytes
  without extending the delivered prefix, even after physical release.
- Preserve `OutputAckCommitted(ack)`: logical ACK succeeded, physical cleanup
  failed. Report that receipt, never repeat the operation as uncommitted.
  Other owners retain their independent leases.

## C. Admit the same request the provider will see

[Core](../../../crates/aw-agent-core/src/agent/services/model.rs) builds one
immutable `ModelRequest` from the final offer, messages and options. It lends
that request to the enrolled journal, then moves it into the admitted call.
The host no longer needs to predict the ordered AW suffix. Only the call
carries dispatch authority.

```rust
// aw_agent_core
impl Agent {
    pub fn load_history_with_requests(&mut self, state: HistoryState,
        journal: Arc<dyn RequestJournal>) -> Result<()>;
}

pub trait RequestJournal: TurnJournal {
    fn start_planned_invocation<'a>(&'a self, plan: InvocationPlan<'a>)
        -> JournalFuture<'a, JournalAppend>;
}

pub struct InvocationPlan<'a> { /* owns start; borrows context and request */ }
impl<'a> InvocationPlan<'a> {
    pub fn start(&self) -> &InvocationStart;
    pub fn context(&self) -> &'a InvocationContext;
    pub fn request(&self) -> &'a ModelRequest<'a>;
    pub fn remaining_bytes(&self) -> usize;
    pub fn into_start(self) -> InvocationStart;
}

impl<'a> ModelCall<'a> {
    pub fn require_admission(&self) -> Result<&AdmittedInvocation<'a>>;
}
```

**One journal, one transaction.** Keep `RequestJournal` object-safe. Upcast
the same `Arc<dyn RequestJournal>` for existing `TurnJournal` calls; don't
build a forwarding implementation. The future borrows the request only
until the admission decision. `into_start` moves the original owned evidence;
the Turn ID comes from `context().turn_id`. `remaining_bytes` is the actual
initial `ModelOutput` allowance for that attempt, not tokens or wire bytes.

Enroll at the history binding boundary, not by discovering an extra listener.
Share `load_history` checks, scope, incarnation, writer fence, journal identity
and settlement. Never persist enrollment in history. A successful
plain rebind clears it; a failed bind leaves the old binding intact. No
inheritance by a fresh Agent. A wrapper must explicitly support the mode.
A request-dependent journal must refuse its plain `start_invocation` path.
No fallback after refusal or loss of the planned path.

1. Freeze the actual request per attempt after steering and narrowing. Before
   new disclosure, check selection, `TurnAccess::check`, original branch,
   current disclosure grants, writer, Stop and deadline. Reject unsupported
   inputs before revealing the request. The initial scope is trusted, scoped,
   local journal admission for public text history, including controller-bound
   Turns. This mode refuses resident or delegated execution, exchange
   admission, private provider continuations, compaction windows, opaque
   generation settings and media. Never strip them to make a match.
   Ordinary use of those features is unchanged.
2. Preserve authority-segment evidence, retry kind, declaration order (including
   empty), original scope and ordinal. Call exactly one start method per attempt.
   The non-clonable plan is Core-constructed, not Debug/serde. It conveys no
   credential, sender, live permit or extra right to store a transcript.
   Optional owner extensions requiring stronger admission must compose in
   that same transaction or refuse before beginning the Turn.
3. The host joins its verified prefix and role instructions to the borrowed
   request once. Use the same encoder for preview and admission. In one local
   transaction compare the live operation, record the original start and
   prepare or reuse the exact first reservation. Compare ordered
   `ToolDeclarationEvidence::from_specs` including effects and the empty
   final offer; a hash of encoded declarations is not a substitute.
   Return `Committed` only after commit. Hold only the operation's
   keyed prepared send and guard. No transaction over network I/O. Preserve
   `DeferredByBudget` only for the eligible opening retry.
4. In `invoke`, `call.require_admission()?` rejects Direct and Bound; like
   `admission` it proves presence, not freshness. Match selection, journal and
   owner via `matches`. Take the preparation once under the exact operation,
   scope and attempt. Compare the actual history, IDs, offer, settings and
   claim to the prepared projection; send the original bytes, never a rebuilt
   request. On mismatch withhold and reconcile. Recheck host authority and
   `call.revalidate()?` after async setup and immediately before **each** send.
   Mark possible dispatch on the original writer at handoff.
5. Corrections and proven capacity retries retain separate physical identities,
   budgets and receipts; never reuse a consumed reservation. Unsent preparations
   close only with owner proof. Lost admission ACK, uncertain dispatch or lost
   settlement → reconcile, never replay. Report an uncertain start as
   `Error::Storage` or `StorageDetail`, not an ordinary veto. Keep paid
   outcomes on later failure.

Platform's two host callbacks, with host-local storage and sender operations:

```rust
// RequestJournal::start_planned_invocation, inside its borrowed future
let ctx = plan.context();
let prepared = operation.prepare_first(ctx, plan.request(), plan.remaining_bytes())?;
operation.commit_start(ctx.turn_id, plan.into_start(), prepared).await

// Provider::invoke; no second preparation or reservation
let admitted = call.require_admission()?;
if !admitted.matches(selection, journal_binding, incarnation) {
    return Err(Error::Denied("provider admission changed"));
}
let send = operation.take_matching(admitted.context(), call.request(), out.remaining_bytes())?;
let transport = sender.ready(&send).await?;
operation.check_dispatch(&send)?;
call.revalidate()?;
out.note_possible_dispatch();
transport.send_once(send, out).await
```

`InvocationFinished` and `Assistant` precede the policy verdict; neither
authorizes a Tool, final delivery or billing. Preserve exact successful
`ToolFinished` checks, physical usage receipts and non-executable rejections.
Do not route through `retry_projection`, `RoundPolicy` or a second Agent loop.
No new controller continuation: [sealed Reads](CONTINUITY.md) still require
the eligible direct owner. No change to erasure or restoration authority.

## D. Process and filesystem adapters

### One Process, two output destinations

[aw-process](../../../crates/aw-process/src/lib.rs) already owns launch,
pipes, cancellation, drain and reap. Reuse it for both flows. Never use
`StreamSnapshot` head/tail as complete command output.

```rust
// aw_process; optional job-output = ["aw-tools/durable"] (batch already on)
pub fn job_sink(writer: OutputWriter, changed: impl FnMut() + Send + 'static)
    -> impl OutputSink;

// aw_process; no Job dependency required for capture
pub use aw_tools::execution_stop::{ExecutionEventSink, StopReason};
pub struct CaptureLimits { pub stdout: usize, pub stderr: usize }
impl CaptureLimits {
    pub const fn per_stream(bytes: usize) -> Self;
}
impl Launch {
    pub fn capture(self, limits: CaptureLimits) -> Capture;
}
impl Capture {
    pub fn require(self, minimum: ContainmentRequirement) -> Self;
    pub fn events(self, sink: Arc<dyn ExecutionEventSink>) -> Self;
    pub async fn spawn(self, control: SpawnControl) -> Result<CapturingProcess>;
}
impl CapturingProcess {
    pub fn pid(&self) -> u32;
    pub async fn wait(self, cancelled: impl Future<Output = ()>) -> CapturedProcess;
    pub async fn stop(self, reason: StopReason) -> CapturedProcess;
}
pub struct CapturedProcess {
    pub process: ProcessResult,
    pub stdout: std::result::Result<Vec<u8>, CaptureError>,
    pub stderr: std::result::Result<Vec<u8>, CaptureError>,
}
pub enum CaptureError { Overflow, Incomplete }
```

- `job_sink` bridges the existing `OutputWriter` operations. A no-op closure
  needs no allocation. Dotlink captures its notification and drain lease in
  the closure. Notify after writer changes, outside its lock. Finish once,
  even on failure; settle a dropped, never-used writer without inventing a
  pipe error. Never synthesize EOF, launch refusal or successful cleanup on
  drop. Keep explicit writer failures visible. No extra spool or runtime.
- Use `Process::spawn_prepared` with the original domain, witness and
  `SpawnControl`. Combine containment minima without downgrading.
  Null stdin and two bounded sinks; `BestAvailable` unless strengthened.
  Allocate on demand within checked limits; zero accepts only an empty
  stream. Count discarded bytes without retaining them.
  Keep the existing small diagnostic snapshot distinct from complete bytes.
  Never put bytes into error messages or automatic Debug output.
- Return `aw_process::Error` only at launch. **Only** `proves_no_start()`
  permits a no-Process outcome. In particular generic `Io` proves nothing.
  After launch retain the factual `ProcessResult` on all capture outcomes.
  Overflow is sticky; continue bounded drain/discard and settle. Otherwise
  require EOF, successful sink finish and exact observed length, or report
  Incomplete. A complete stream does not imply exit success or containment.
- The host records intent before spawn. `SpawnControl` preserves the actual
  launch fence, cancellation and absolute deadline. Return the running handle
  so the host can bind its PID/start identity before waiting. Registration
  failure → stop and settle. No second timeout window or background restart.
  Implement both waits with `Process::wait_with_stop` (a ready reason for
  `stop`), preserving a concurrent natural exit. Dropping the handle is
  abandonment, not proof of settlement.

```rust
// Dotlink: retain the host's existing drain lease for the sink lifetime.
let sink = job_sink(writer, move || {
    let _keep_alive = &drain_lease;
    job.notify_output_changed();
});
options.stdout = Some(Box::new(sink));

// Platform: choose capture instead of attaching spool writers.
let running = launch.capture(CaptureLimits::per_stream(max))
    .require(minimum).spawn(control).await?;
let result = match record_started(running.pid()) {
    Ok(()) => running.wait(cancelled).await,
    Err(error) => return reconcile(error, running.stop(StopReason::RuntimeError).await),
};
accept_command(result) // host checks both streams, terminal and cleanup
```

Platform's [bounded command](https://github.com/abird-ai/abird-platform/blob/f7e03358/pkgs/srv/abird-controller/src/execution.rs#L1679)
is synchronous and closes an overflowing reader. Don't assume drain/discard,
a spawn-to-registration gap, or Unix group evidence is equivalent. Qualify
the command class before migration. No implicit Tokio runtime, Podman
ownership, restart signalling, busy-executable retry or image policy in AW.

### Borrow lines, preserve source bytes

```rust
// aw_tools::read
pub struct LineSpan<'a> {
    pub offset: usize,  // byte start relative to window.raw
    pub raw: &'a str,  // including the actual terminator, if any
    pub text: &'a str, // logical payload
}
impl<'a> TextWindow<'a> {
    pub fn line_spans(&self) -> impl Iterator<Item = LineSpan<'a>> + 'a;
}
```

Borrow `raw` independently of the window handle. One forward scan, no
line vector. Number via `window.first` plus the enumerated index. Match
`str::lines`: LF and CRLF stripped only from `text`, lone CR preserved,
blank lines retained, no synthetic line after a trailing LF. For `alpha\r\n`
charge seven bytes and report five payload bytes. `has_more` means suffix;
a skipped prefix is independently partial.

Use `read::select` and `LineMatcher::literal` on the already authorized buffer.
No fallback read for form feed. The caller checks empty/past-EOF semantics,
counts total lines if needed and owns file identity, classification, digest,
attempted scans, breadth-first order, context selection and retained proof.
Don't change AW filesystem defaults or substitute a globally ranked search.

### Check mutation access without performing it

```rust
// aw_tools::filesystem::request, rw
pub enum MutationScope { AsRequested, IncludeCopySubtrees }
pub enum PreflightError<E> { Invalid(Error), Backend(E) }

impl Request {
    pub fn check_mutation<B>(&self, backend: &B, scope: MutationScope)
        -> Result<(), PreflightError<B::Error>>
    where B: SecuredFilesystem + ExplicitPathBackend;
}
```

- Require a parsed mutation, never a read. Factor path intent from
  `access_paths` and the [operation owner](../../../crates/aw-tools/src/filesystem/operations.rs).
  Resolve only explicit final content links, allow a missing final name only
  for create-or-replace, reauthorize the resolved target. Patch adds and
  namespace operations do not follow the final entry. Submit the complete
  access/extent set to `SecuredFilesystem::preflight_mutation`.
- The operation owner checks exact paths for nonrecursive copy, subtrees
  for recursive copy/move and the requested extent for removal. Canonical
  `cp` already admits directories, so both scopes require subtrees today.
  `IncludeCopySubtrees` only strengthens file-only copy, preserving
  [Dotlink's replay restriction](https://github.com/abird-ai/dotlink/blob/6df23fac/src/mcp/tools/shared_native.rs#L617).
  Preserve read/write asymmetry, protected descendants and exclusion holes.
- No payload read, mutation lock, staging, approval or transferable grant.
  Host checks replay identity, source and current disclosure independently.
  Live execution repeats current checks. `footprint` remains scheduling-only.
  Apply the same lexical checks and reject aliased patch targets by the
  backend's `mutation_path_key`. Partial/unknown publication requires
  inspection, not retry.

```rust
// After Dotlink's replay source and Tool checks:
let request = request::parse(tool, arguments, limits)?;
let backend = machine.shared_fs.backend_for_request(&request)?;
request.check_mutation(&backend, MutationScope::IncludeCopySubtrees)?;
```

## E. Small public surfaces and adoption

### Name the types a host must supply

Use re-exports, not wrappers. In `aw_agent_core::runtime` expose the actual
kernel types needed by `HostRuntime` and `AgentSessionController`:

```rust
pub use aw_agent_kernel::{
    actor::{ActorKey, ActorKind, ActorState, RuntimeKey},
    envelope::{Access, Budget, Envelope, EnvelopeSpec, ExactGrant, Network},
    message::{Accepted, ActorMessage, ContentType, ControlKind, Kind as MessageKind,
              Scope as ControlScope, TurnTarget, MAX_PAYLOAD_BYTES},
};
```

Keep `runtime::Delivery` unchanged. Queued input and Applied cancellation
are different; neither confirms execution. Keep `tool::ToolBindingSnapshot`,
`provider::AdmittedInvocation` and other existing module paths. No second
mailbox or re-export of the whole kernel.

### One bounded JSON writer

Share [the control writer](../../../crates/aw-control/src/bounded_json.rs)
behind a small `aw-control/json` feature (serde and serde_json only). `wire`
includes it, not the reverse. Keep `raw_value` on `wire` only. No default
dependencies for Control or any new kernel dependency. Core and Tools can
select `json` without enabling each other or the control protocol.

```rust
// aw_control::json; T: Serialize + ?Sized on each function
pub fn size<T: Serialize + ?Sized>(value: &T) -> serde_json::Result<usize>;
pub fn size_within<T: Serialize + ?Sized>(value: &T, limit: usize)
    -> serde_json::Result<Option<usize>>;
pub fn to_vec<T: Serialize + ?Sized>(value: &T, limit: usize)
    -> serde_json::Result<Vec<u8>>;
```

Count compact JSON or write it once, inclusive limit, checked arithmetic.
Only actual bound exhaustion means `None`; track that in the writer rather
than guessing from an arbitrary serializer error.
Keep `limits::{bounded_json,json_size,json_size_within}`, `budget::json_len`,
`bounded_json_size` and `serialized_result_len` with existing error contracts.
No new parsing semantics. Don't count and then serialize when bytes are needed;
use the bounded bytes directly. Keep real request encoders for costs affected by
repairs, nested envelopes or provider settings.

### Upgrade in place

1. **At existing pins:** Dotlink should check `proves_no_start` and distinguish
   missing/null/zero ACK offset before optional-field deserialization. Use
   `json_len`, `Tool::from_name`, `Tool::ALL`, `Toolset::tools` and
   `OperationId::provider_graph_eligible` rather than local copies.
   Keep the explicit product allowlist, replay table and concurrent-read
   policy. An added AW Tool is not automatically exposed. Do not infer
   replay sensitivity from effect alone.
2. **At a qualified AW revision:** replace `direct::graph_status` with
   the `output.status` field. Consume `output.body.into_text()` or borrow
   via `graph_text`; use `graph_error_status` for errors.
   Map per-stream `StreamCapture`, not removed flat counters or unconditional
   `Some(total_bytes)`. Preserve unknown and failed drains. Use exact
   projection on shared output first; keep a legacy delivery fence while
   that owner is still in use.
3. **Platform:** replace the dormant projection only at its planned migration.
   Use `RoundPolicy`, `OrderedMessages`, the actual admitted request and
   [independent response codecs](../provider-contracts-2026-12-20/RESPONSES.md).
   No duplicate SSE parser. Controller selects independent reads, approval and
   correction; Z owns restricted sending, gateway validation and billing.
4. **Packaging:** one exact AW Git revision across all direct and transitive
   AW crates, including target-only dependencies. For offline substitution
   verify original manifest and lock source IDs against the locked Nix input
   **before** patching: a Cargo patch can resolve a wrong revision. Use one
   workspace root, map selected crate paths with workspace relatives intact,
   transform only matching lock sources, verify the resulting locked graph and
   feature union. No manifest text surgery, mixed revisions or global SDK
   feature bundle. Keep public product protocols independent of AW types.

   For example, in the disposable build tree only, change the source of
   `[workspace.dependencies.aw-agent-core]` from `git` + `rev` to
   `path = "<locked-aw-root>/crates/aw-agent-core"`. Keep `version`,
   `default-features` and `features`. Apply the same rule to each selected
   direct crate, not each transitive manifest. Check package identities
   with `cargo metadata --locked --offline` and inspect
   `cargo tree -e features` for each consuming target. Codec-only users
   must verify the resolved graph still excludes HTTP/TLS.

### What would qualify adoption?

- **Dotlink:** run the existing MCP, Job, shell and replay suites on its
  actual locked build. Check unchanged wire output where required and the
  intentional ACK-null refusal. Retire the shared-path byte reserve, duplicate
  escaping math, sink and mutation resolution only when their callers use the
  owners above. Qualify AW's stdio shared-Job journey against that binary;
  a media-only pass is not Job evidence.
- **Platform:** compile the real controller adapter and restricted sender
  separately. Exercise approval refusal, one committed start per attempt,
  cancellation at dispatch and lost ACK in existing fixtures. Remove
  prediction of AW's request suffix, not independent authority checks.
  An unused kernel import or an AW-only mock does not qualify integration.
