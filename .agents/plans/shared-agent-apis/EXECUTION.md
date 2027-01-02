# Where Agents, Tools and extensions run

**Server CLI default: one private process per active Session.** [Rollout](TODO.md#execution-placement) · [Cutover criteria](#cutover-criteria).

## Current support

- Ordinary CLI, SDK and RPC calls stay direct. `aw agent` / `aw serve`, `aw web`
  and `aw team serve` accept `--session-execution in-process|process|sandboxed-process`.
  The server still owns listeners, pairing, credentials, claims and Store.
  Do not use this switch to run an untrusted executable.
- [Hosted API](../../../crates/aw-host/src/execution.rs): exact routes, groups
  and grant-filtered children. Feature `worker` adds
  [private processes](../../../crates/aw-host/src/execution/session_process.rs),
  [Agent groups](../../../crates/aw-host/src/execution/agents.rs) and
  [compute Tools](../../../crates/aw-host/src/execution/components.rs).
  Private activation takes `prepared.activate(agent, executable)?`; shared
  children bind through the same `agents::Group`. A custom executable must
  dispatch the matching private entry with the same installed image before
  starting host services. The v1 launch arguments identify the entry points;
  a v2 readiness handshake checks the private protocol and sandbox selection
  before any Session data or component request. See [Session](../../../tests/session_residency.rs)
  and [group](../../../crates/aw-host/tests/component_workers.rs) examples.
- The [resident protocol](../../../crates/aw-agent-core/src/resident.rs)
  keeps a real Agent, history and installed Tools in the worker. One
  [driver](../../../crates/aw-agent-core/src/agent/drive.rs) runs locally
  **or** there. The owner serves [scoped operations](../../../crates/aw-agent-core/src/agent/services.rs)
  under the original TurnMachine. It retains provider selection, private
  continuation, prompt attachments, context and policy hooks, claims, approvals
  and the journal. A worker cannot introduce calls or authorize an effect.
  The owner checks the installed registrations and grant generations before
  provider disclosure and Tool entry. A changed checkpoint or committed
  native harness installation retires the lease even if the next Turn ID
  is unchanged. Preparation and failed CAS do not. A lost or abandoned generation
  stays fenced across history resets. A settled incomplete reply is not loss.
  Store recovery uses the original Run ticket under its writer fence. If
  normal failure settlement already scheduled a retry, recovery disarms
  that attempt without consulting the listener's current participant.
- Stock image: filesystem reads and mutations, reviewed Writes and shell,
  Graph and Jobs, questions, Events and explicitly granted managed child MCP
  Tools. The guest parses proposals and projects results; bounded filesystem
  access, routing, process execution, State CAS and authenticated MCP
  transport stay with their capability owners. Approved revisions are checked
  again. Ordered Read and shell waves can yield the guest lane while owner
  operations overlap. No second generation loop or serialization of Rust closures.
- Linked images can install authored parents with scoped child Reads and
  typed State writers. Normal journal, hook and authority restrictions still
  apply. The original provider handles media and structured options. A
  replacement offer cannot widen the installed registration or grant pins.
- [Optional resource domains](RESOURCES.md) separate the aggregate
  Session tree from smaller worker limits. Linux enforces them before exec;
  owner services and explicitly shared peers remain distinct.
- [Shared broker](../../../crates/aw-host/src/execution/broker.rs): at most
  32 worker processes and 128 lanes per host process. Reserve before launch,
  bound frames to 16 MiB and charge through reap, including abandoned launches.
  Private shutdown waits for reap. Release a failed launch reservation
  only on proven no-start. Raw spawn I/O can include post-launch setup.
  Uncertain launch or reap consumes capacity until host restart.
  Linux Compute additionally limits descriptors, syscalls, address space
  (1 GiB) and lifetime CPU (one hour). No implicit sandbox on plain processes.
- Independent stateless Reads support bounded threads, per-Agent, explicitly
  shared and per-call workers. Resident calls retain the selected team from
  validation through revision and effect. ABI 3 executable peers keep their
  [per-installation process](../../../crates/aw-host/src/execution/plugins.rs);
  loss during a parked UI port retires the connection. No generic callback
  transfer, arbitrary plugin cohosting, MCP resource worker or Wasm engine.
- Native CLI `--subagent-execution` is an explicit grant: first mode is the
  default; repeat to offer choices. No flag means no model placement field.
  CLI delegation does not enable server delegation. Unsupported child Toolsets
  fail before launch. Shared Agent groups are SDK-only.

**Target design below.** Examples and defaults below describe the planned
end state, not a promise that every combination works at this checkpoint.

One hosted [Agent](../../../crates/aw-agent-core/src/agent.rs), one Tool registry
per Agent, one authoritative journal. Placement is host composition, not a new
Actor kind, Tool effect, execution site, provider route or permission.

[Defaults](#defaults) · [Sharing](#one-placement-vocabulary-for-tools-and-extensions) · [Children](#children-default-constrain-then-let-the-model-choose) · [Host API](#bind-once-then-use-the-same-agent) · [Plugins](#plugins-are-components-not-a-second-execution-framework) · [Failure](#failure-is-not-a-retry)

## Defaults

```rust
use aw_host::execution::{Execution, Worker, Placement, Children, Child};

let local  = Execution::local();                          // aw, SDK, stdio
let server = Execution::per_session(Worker::process());   // aw serve
let locked = Execution::per_session(Worker::sandboxed(profile));
```

| Host | Agent and its Tool implementations | New child Session |
| --- | --- | --- |
| Plain `aw`, SDK, CLI/RPC | Caller process, direct calls | With parent |
| `aw serve` / `aw agent`, `aw web`, `aw team serve` | One private worker per active Session | Own worker |
| Explicit sandboxed Session | Same layout, verified OS profile | Own worker under that profile |

No extra process, thread pool or IPC for native local use. No second worker
for Tools on servers. Intrinsic child programs (shell, stdio MCP, process
extensions) retain their launch contracts. Serving does not enable model
delegation. Keep trusted native callbacks local to their Agent by default.
Require explicit host selection for external code; never auto-load it.

Trusted startup: `--session-execution in-process|process|sandboxed-process`.
Require an installed profile for the last. Clients and views cannot change
placement. Unsupported choices fail before activation, never fall back.

## One placement vocabulary for Tools and extensions

```rust
// One additional process per Agent for its native Tools.
let separate = Execution::local()
    .tools(Placement::per_agent(Worker::process()));

// One additional process across the cohort; four threads, compatible code only.
let group = supervisor.component_group(&cohort, Worker::process().threads(4)?)?;
let shared = Execution::per_session(Worker::process())
    .tools(Placement::shared(&group))
    .extensions(Placement::shared(&group));

// Match exact bindings, never model-supplied names.
let mixed = Execution::per_session(Worker::process())
    .extensions(Placement::per_installation(Worker::sandboxed(plugin_profile)))
    .place(&parser, Placement::per_call(Worker::sandboxed(parser_profile)))?
    .place(&trusted_package, Placement::shared(&group))?;
```

**Worker** describes *how* code runs. **Placement** describes *which*
invocations share it. Code format, placement and authority are independent.

| Worker | Fatal crash reaches | Security |
| --- | --- | --- |
| `Worker::threaded(n)?` | Enclosing process | Bounded scheduling, no OS isolation |
| `Worker::process()` | Worker and its residents | Same OS user; not a sandbox |
| `Worker::sandboxed(profile)` | Worker and its residents | Verified OS restrictions, or no launch |

`.threads(n)?` configures a process's bounded team. It cannot raise Tool
wave widths or make a serial extension concurrent. Threads cannot span
processes. Agent and callback groups have distinct handles so callbacks
cannot accidentally join the owner or an Agent group.

| Placement | Reuse key within one supervisor |
| --- | --- |
| `with_agent()` | Direct in the current Agent; no worker allocation |
| `per_agent(worker)` | Placement handle × Agent incarnation |
| `per_installation(worker)` | Placement handle × pinned package installation |
| `shared(&group)` | One explicit group generation |
| `per_call(worker)` | Fresh for one invocation, including validation through settlement |

Cloning a placement preserves identity. Applying one placement to many
registrations shares by the key above; two independent `per_agent` values
create two sidecars even with identical specs. Groups are lazy. No global
pool by name, profile or executable. Each group admits only mutually trusting
members with compatible tenant, site, code, disclosure, limits and sandbox.
Never union mounts, credentials or grants. A sandbox does **not** protect
group members from one another. Refuse incompatible membership.

Resolve once: exact member → package → extension default for plugin members
(including Tools) or Tool default for ordinary Tools. Enforce the host's
minimum containment on **every** route. Reject missing/duplicate selectors,
incompatible package splits or code that cannot run at the target. Do not
double-wrap an extension Tool in a second worker. Standalone Actions, Views
and Handlers need an installation, group or call lifetime, not a fake Agent.

## Children: default, constrain, then let the model choose

```rust
// All children together, but outside their parent.
let team = supervisor.agent_group(&cohort, Worker::process().threads(4)?)?;
let fixed = Children::new(Child::Shared(team)); // no model choice

// Omit "placement" to stay with the parent. Only the host can add choices.
let options = Children::new(Child::WithParent)
    .offer("isolated", Child::Own(Worker::process()))?
    .offer("restricted", Child::Own(Worker::sandboxed(review_profile)))?;
let plan = Execution::local().children(options);
```

`WithParent` always means the **actual parent worker**, never the listener.
`Own` means a fresh residence for that child Session, not for each Turn.
Each child has its own Agent, Actor, state, journal binding and budget.
Sharing a process does not grant access to another Agent's history or Tools.
It *does* share memory and fate, so require explicit trust to co-locate.

- Intersect explicit host offers, creation and placement grants, parent
  ceilings, live Actor Envelope, [pinned harness](../../../crates/aw-agent-core/src/harness.rs)
  and platform support. A harness can fix or narrow, never widen. Enforce
  actual restrictions recursively, not an ordering of profile names. A
  sandboxed parent cannot request unrestricted descendants or Tools.
- Without a choice grant keep the [`agent` schema](../../../src/subagents.rs)
  unchanged. Otherwise expose bounded labels only, e.g.
  `{"task":"review","placement":"restricted"}`. No PID, executable, group,
  mount or sandbox definition. The schema is cached: resolve **(harness
  revision, placement)** as one live [offer](../../../crates/aw-policy/src/offer.rs).
  Omission selects the authorized default key. Reject ambiguous, unavailable
  or revoked pairs without substitution. Bind the selected harness revision,
  digest and policy generation together; no live retargeting by label.
- Resolve before allocation, Git work or disclosure. Revalidate at launch
  and entry. Include explicit choice in constructor identity; preserve old
  omitted-field fingerprints. Replay only reads the original receipt under
  current disclosure rights; it does not re-resolve today's default. Require
  proof of the same resolved placement on reactivation or block. No new
  durable or harness format without separate approval.
- Charge depth, children, worker slots and funding across recursive
  delegation, Graph nodes, background jobs and continuations. A shell grant
  does not authorize worker placement or vice versa.

## Bind once, then use the same Agent

Placement is decided **before constructing** the Agent, never by swapping
an executor on a live Agent. Keep placement out of
`Agent::builder().provider(selection).tool(...).build()?` and borrowed
`Generate` requests. No worker dependencies in
`aw-agent-kernel`, `aw-embedded` or the direct Agent API.

```rust
// Host SDK sketch. Configuration has no launch or effect authority.
let prepared = supervisor.prepare(&plan, &components, &owner)?;
let mut session = prepared.activate().await?;
let result = session.generate(Generate::text(prompt), cancel, observe).await?;
session.retire().await?;
```

- `aw_host::execution` owns placement. `prepare` checks the authenticated
  binding, pinned components, platform and capacity without launching code.
  `activate` rechecks, acquires a residence and installs exact bindings.
  Retiring a member releases its lease, not its group. Drop requests stop;
  only confirmed quiescence releases custody.
- Keep [Actor admission](../../../crates/aw-agent-core/src/control.rs)
  and the claim guard in the owner. In `run_claim`, preserve the gated prompt:
  verify the Input and Agent binding, drive `prompt_with_step_gate` on the
  resident Agent with its original authority segment and scope, then finish
  only the matching claim. Do not send claimed work through ungated
  `generate_from`. Keep that direct path. No second loop or RPC per transition.

### Worker-installed code

```rust
// Linked into the chosen worker image. No dynamic Rust ABI.
fn install(image: &mut WorkerImage) -> Result<()> {
    image.tool(parser_pin(), |ports| Parser::new(ports.files()))?;
    image.hook(review_pin(), |ports| Review::new(ports.questions()))?;
    Ok(())
}
```

Factories build ordinary Tools and Hooks with only their declared, scoped
ports. Bind to [frozen components](../../../crates/aw-host/src/harness.rs),
source epoch, implementation and contract. Not a second registry or grant.
Existing closures, `Arc<dyn Tool>`, native State writers and borrowed ports
remain local unless explicitly adapted. A proxy running the actual Tool
in the owner does not meet an isolation request. Keep
[`CapturedToolGrant`](../../../crates/aw-agent-core/src/tool.rs) with its
issuer. Never deserialize a grant, gate or `ToolContext`.

### Ownership

| Stable owner | Session residence | Optional component residence |
| --- | --- | --- |
| Listeners, auth, clients, pairing, admission, Actor mailbox, scheduling, supervision | Original Agent, conversation projection, context, hooks, TurnMachine, Tool registry, proposal validation, waves, streaming | Selected Tool or extension code, including validation, parsing, execution and rendering |
| Exclusive Store and writer epochs, Queue claims, journal, usage, approvals, live grant checks, effect brokers | Scoped adapters to the original owners; no Store reopen, no serialized authority | Only exact call-scoped ports and approved data, no ambient Agent or shared State handle |
| Provider/account selection and configured credential custodian | Provider call through authorized adapter, private continuation at its authorized endpoint | No provider credentials or sibling history |

A crash in the Store, credential custodian or any callback deliberately
left in the owner still reaches that owner. Only bounded trusted adapters
belong there. Worker replies are data, not authority.

### Ports, not a remote Rust object graph

- **Turn.** Owner claims the original Input, verifies writer/Actor identity,
  retains the claim guard and services the exact journal handle in its original
  receipt / Queue task scope. Forward [journal operations](../../../crates/aw-agent-core/src/journal.rs)
  including distinct invocation admission, authored intent acknowledgement and
  settlement. No Store access in workers. Synchronous permission snapshots may
  reject locally but cannot authorize a subsequent effect.
- **Model.** Preserve preflight, original selection and private continuation,
  request evidence, per-send admission, cancellation, ordered deltas and usage.
  A provider port resolves the bound account and actual credentials at the
  custodian. Recheck disclosure at send. No bearer token or reusable vault
  capability in a worker. Keep borrowed settings at their endpoint when
  possible; unsupported cross-boundary settings fail before a paid request.
- **Tool preflight.** Preserve synchronous `Tool::validate` on the direct path.
  At the existing preflight sites, including after revisions, a remote binding
  checks the pinned declaration locally and **awaits** semantic validation
  in the chosen worker. No effect ports during validation. Existing peers
  with no validation verb keep their original schema check and parse at
  invocation; never call an effectful callback as a probe. Reject a profile
  requiring stronger preflight than the adapter provides. Retain the same
  prepared invocation through review, dispatch and settlement. Reject or
  release the whole batch before effects on any preflight failure. Reserve
  bounded capacity for the full preflight or reject, never wait on oneself.
- **Reviewed dispatch.** Register the exact forwarding adapter in the Agent.
  Its original [`NativeToolCall`](../../../crates/aw-agent-core/src/agent/native_write.rs)
  consumes approval with that adapter and the original argument reference
  after journal ACK. Never transfer pointer identity. The owner binds a
  single-use slot to that approval, the admitted bytes, call, registration,
  worker generation and deadline. Only the designated implementation can
  consume it. Recheck at entry and physical commit. Keep atomic check + commit
  in the owner, never across IPC. Authored Read and State need their own
  scoped operations; reject unsupported placements, never fall back to
  ordinary `execute`.
- **Control.** Route questions, approvals, steer, cancel, revocation, output
  gates and events to the existing controller. A worker cannot approve its
  own request, replace a pending Input or unilaterally settle a Run. Preserve
  existing durable ordering even if a client or worker disconnects.

| Tool family | Move with the implementation | Keep at the capability owner |
| --- | --- | --- |
| Filesystem, search, mutations | Canonical `aw-tools` request, scan, transform, render | Exact root/layout leases, bounded reads, staging and guarded publication via [secured backends](../../../crates/aw-tools/src/filesystem/backend.rs) |
| Shell, Graph, Job controls | Request handling, planning, projection | Authorized launch, process custody, Graph barriers, Job identities and receipts |
| Agent, Events, watches, approvals, questions | Tool callbacks, validation, projection | Parent grant and budget, lifecycle, subscriptions, human response |
| Reviewed writes, authored reads, State | Original specialized dispatch | One-use approval, ordered child journal ACK, typed owner-side CAS |
| MCP, extensions, SDK Tools | Bound adapter or worker-installed factory | Existing external process/site, source leases, exact contracts; never downgrade Unknown to Read |

## Plugins are components, not a second execution framework

```rust
// Host-selected artifacts and runtime adapters, not model arguments.
let review = components.process(&pinned_node, &review_script, &expected_offer)?;
let lint = components.wasm(&engine, &module, &guest_limits)?; // future adapter
let plan = Execution::local()
    .place(&review, Placement::per_installation(Worker::sandboxed(node_profile)))?
    .place(&lint, Placement::per_agent(Worker::sandboxed(wasm_profile)))?;
```

- **One publication root.** [ExtensionRegistry](../../../crates/aw-agent-core/src/extension_registry.rs)
  retains exact member roles, interfaces, schemas and source epochs.
  Artifact selection above is inert. Discovery runs code: apply containment
  **before** module loading, top-level code, registration, `describe` and
  validation. A claimed revision is not artifact authentication.
- **Native Rust.** Trusted linked code can stay direct. Otherwise install
  its factory in the worker, including teardown. Never load an untrusted
  library in the owner to discover metadata.
- **TypeScript, JavaScript and other executable peers.** Reuse
  [ProcessLaunch](../../../crates/aw-extensions/src/launch.rs) and the
  [TypeScript SDK](../../../examples/process-extension-ts/README.md).
  The runtime itself is the worker. Pin runtime, entry and package inputs.
  Authors still use [`defineAgentTool`, gates and `serveMembers`](../../../examples/process-extension-ts/agent.mts).
  Place the complete offer once, not one Node instance per callback.
  No implicit downloads, shell or environmental secrets. Keep ABI 2 distinct,
  stock ABI 3 CLI discovery-only and Rust host installation explicit.
  Today's ABI 3 connection is single-flight. Reject unsupported concurrency
  or grouping, never silently add peers or fork package state.
- **Wasm (future optional adapter).** Pin engine, module and imports. No
  ambient WASI. Bound memory, tables, stack, fuel, host calls and wall time;
  interrupt stuck guests. Cache immutable compiled code, not mutable state
  across principals. A trap can stop one invocation; an engine abort requires
  a process boundary. No mandatory JS runtime or Wasm engine.
- **All callable roles.** Tools, Hooks, Actions, Event Handlers, Views and
  UI callbacks share placement and lifecycle. Preserve [allowed roles and ports](../../../crates/aw-control/src/process_extension.rs);
  do not export vault, trust or sandbox drivers. Inert definitions stay inert.
  Gates fail closed; a failed View is unavailable, not a failed Turn.
  Handler replies never ACK delivery on the service's behalf.
- **One scoped call.** Reuse [invocation releases](../../../crates/aw-extensions/src/callback.rs).
  Requested ports grant nothing. Bind caller, package generation, member,
  scope and deadline. Nested calls inherit the tightest deadline and share
  depth, bytes and work limits. Reject cycles and busy single-flight peers.
  Close ports on return, cancellation or loss. No background authority.
- **Replacement.** Reject per-call placement for stateful contracts needing
  affinity. Keep [restart, reload and withdrawal](../../docs/SDK.md#restart-one-retired-abi-3-member-set)
  fences: suspend affected Handlers, drain pins, inspect uncertain work,
  publish atomically and require fresh Tool source epochs. No automatic
  restart, rebind, permission transfer or weaker launch.

### Adapter boundary

- Keep policy above the runtimes. `aw-host` composes installed code with
  placement. [`aw-process`](../../../crates/aw-process/src/lib.rs) and
  `aw-platform` own physical process and sandbox lifetime. `aw-extensions`
  owns package handshakes, scoped callbacks and retirement. No dependency
  from those layers back to the host. Reuse [prepared launches](../../../crates/aw-process/src/launch.rs)
  for protocol pipes rather than adding a second child supervisor.
- Treat execution requirements as part of binding. A process-only peer
  cannot become a linked callback. A serial package gets at most one live
  call. Cross-package sharing requires an adapter that explicitly supports
  multiple packages in one trust cohort, separate instance state and
  independently revocable call slots. Otherwise refuse before loading code.
- A runtime adapter supplies an inert pinned description and supported
  placements, instantiates inside the selected boundary, and serves existing
  typed callbacks. It cannot choose its own placement. Share lifecycle and
  capability checks, **not** a universal byte-oriented `execute` trait.
  Keep native values borrowed, process ABI frames bounded and Wasm imports
  typed. Do not marshal a local Rust call through JSON for uniformity.

## Worker lifetime and cost

- Key Session residence by authenticated realm, Session, binding and placement
  generation, **not** connection, tab, participant slot, PID or Turn. One
  active branch per binding; drain and fence before retargeting. Reuse across
  Turns and follow-ups. Launch on demand, retire idle only after quiescence.
  Never evict non-reconstructible in-memory state silently.
- Reserve bounded slots and bytes across all controllers, including detached
  work. Backpressure or refuse before admission; never fall back to the owner.
  Limit each member as well as the group. Retain ToolPolicy wave widths and
  effect barriers. No new thread per call. A blocked parent waiting for a child
  must release its scheduling lane; reserve control progress independently.
- Re-exec a trusted worker entry, never fork a live runtime. Clear the
  environment and inherited handles except the private channel
  and explicit grants. Require the selected sandbox driver, resource limits,
  filesystem/network restrictions and descendant custody **before** releasing
  Session data. Require verified reap. A process group or `catch_unwind`
  is not a sandbox.
- Private, bounded duplex framing. Negotiate contract and feature support
  once per worker generation. Correlate requests to owner-issued, single-use
  call slots scoped to member, generation, Run and operation. No public
  listener or ambient command channel. Bound inflight data, result sizes,
  queues and deadlines. Allow interleaved independent calls, reject stale
  generations, duplicate replies and out-of-order evidence within a call.
  No mutex, Store transaction or dispatch slot held waiting on a callback
  that needs it. Cancellation targets one call, not all group members.
- Compile placement once to a direct path or an exact worker handle per
  registration. Keep local calls borrowed, without wire buffers or mandatory
  async indirection. Send history once at activation and changes thereafter;
  preserve order and final answer boundaries when batching stream fragments.
  For large data, prefer bounded chunks or explicitly authorized read-only
  buffers, not JSON copies of the whole transcript per callback.

## Failure is not a retry

1. On channel failure, crash or watchdog expiry, atomically stop admission and
   fence the lost generation at every owner port. Fence the Actor only on
   loss of its own residence, not a missing external callback. Require
   active, matching generations in `allow_tool` and both
   `with_authorized_tool_commit` paths, not just a matching Envelope. Keep a
   settlement-only path for already admitted factual results. Revoke pending
   approvals; cancel exact work, drain journal writes and owned effects, stop
   and reap. If physical completion cannot be proven, retain inspection custody.
2. A dead Session worker invalidates only its residents. A lost shared component
   worker interrupts all its dispatched calls, not unrelated Turns. Fail
   unstarted requests without inventing receipts. The owner keeps listeners,
   pairing, pending Inputs and unrelated workers alive.
3. Reuse the [Store receipt projection](../../../crates/aw-store-sqlite/src/journal.rs)
   for **one** original Run, not global startup recovery. Verify owner process
   and generation, writer epoch, Session, branch, Run, Turn and original Input
   in the transaction. Preserve paid results and usage. If settled, only finish
   pending branch CAS attachment. Otherwise close unfinished sends as unknown
   and unfinished Tools as interrupted; preserve hazards, audit and notify.
4. Keep uncertain claims Unknown, not Settled. Give `persist_finish_in` a
   distinct worker-loss disposition: the startup recovery flag can schedule
   `retry_unknown`. Suppress autonomous retry on worker loss. A new generation
   may serve fresh authorized work after reconciliation, never an implicit
   continuation.

## Cutover criteria

- Prove actual residence using one loopback provider and a Tool that reports
  its observed process. Two Turns in A reuse one worker; B differs. Abort
  **inside the Tool**. The server, pairing and B survive; A's intent remains
  visible, with no duplicate send or effect. A kernel-only worker, an isolated
  validator or restarting the listener fails this test.
- Reuse the same scenario for a shared multi-thread Tool group. Correlate
  concurrent calls; cancel one without cancelling its peer, then lose the
  group. Check stale completion, revoke/regrant, exact approval and unrelated
  progress. Deny a forged or widened child placement before allocation.
- Use the existing TypeScript package to test loss during a nested port call
  and stale callbacks after retirement. Verify no second effect, leaked release
  or Handler ACK. For Wasm, test guest trap, fuel exhaustion and engine death
  separately when an engine is selected.
- Check sandbox denial of unauthorized access and unsupported launch without
  fallback. Compare local and resident history, streamed output, usage and
  receipts. Measure local overhead, cold activation, warm Turns and resident
  memory before tuning. Keep no_std/alloc, minimal and stateless cuts.
