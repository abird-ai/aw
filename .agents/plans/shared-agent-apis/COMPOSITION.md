# Agent composition

[Plan](README.md) · [Sessions](SESSIONS.md#each-child-has-its-own-session) · [Placement](EXECUTION.md#children-default-constrain-then-let-the-model-choose) · [Resources](RESOURCES.md#choose-the-boundary) · [Work](TODO.md#agent-composition) · [Checks](TODO.md#composition-checks)

**Design and target examples.** Composition is a property of AW, not a
separate subagent runtime. See the [current SDK](../../docs/SDK.md#offer-a-specialist)
for implemented spellings and limits.

> An Agent is an independently executable capability. It can be used directly, bound to a persistent Session, offered as a Tool to another Agent, or exposed through a standard protocol. Composition changes how the Agent is reached, not its fundamental execution semantics.
>
> Where an Agent runs, whose resources it consumes, which capabilities it possesses, what context it receives and how long it lives are independent, explicitly composable decisions.

Use the same configured Agent independently, inside another Agent as a
Tool, or through MCP. A caller should not have to build a child scheduler,
copy a transcript or translate a Tool call into a second execution loop.

- [Start with the caller](#an-agent-is-a-tool) · [Multiple specialists](#multiple-specialists)
- [Execution environments](#execution-environments-are-an-independent-choice) · [Resources](#resource-composition-must-be-recursive-too) · [Workspace access](#one-workspace-without-a-deadlock)
- [Typed boundaries](#typed-specialist-boundaries) · [Delegation or handoff](#who-answers-next) · [Discovery](#discover-before-disclosing)
- [Fresh or persistent](#reusable-agents-versus-running-agents) · [Names or a catalog](#named-tools-and-the-agent-constructor) · [Call lifecycle](#one-call-from-proposal-to-result)
- [MCP, prompts and skills](#mcp-servers-prompts-skills-and-resources) · [End-to-end example](#bring-everything-together)
- [What exists](#what-we-have-and-what-we-need) · [Implementation order](#implementation-order)

## Current implementation

- [Direct](../../../crates/aw-agent-core/tests/specialists.rs): same
  selection, ordinary Process dispatch, fresh nested calls and reusable
  function Reads or per-incarnation `tool::read_factory` handlers;
  `Agents::insert` takes an already named specialist.
  Explicit typed projection, ranked selection, metadata-only search and
  [delegation progress](../../../crates/aw-agent-core/src/agent/specialist/progress.rs).
  Search keeps public metadata and revocation checks, not worker lanes or
  implementations. No private state or approval inheritance.
- [Placement](../../../crates/aw-host/tests/component_workers.rs):
  `Group::place` on an authorized prepared Session, one reserved lane per
  model-only child. Repeated placement reserves an ordered set of distinct
  child Sessions. [Nested placement](../../docs/SDK.md#choose-a-worker)
  consumes an unused branch with its own explicit placements. The parent
  group is immediate, not always the root. Named and catalog offers share
  the same attempt ledger, depth checks and retirement. Don't mix placed
  and direct entries. `place_each` replenishes a model-only leaf at batch
  preflight from an explicit host supplier in the same `WithParent` or
  `Shared` group. Child preparation excludes the parent by Session ID and
  canonical reference. A group excludes aliases through lane retirement.
  No new process or nested factory.
- [Persistent](../../../crates/aw-host/src/service/collaborator.rs):
  `agents.collaborator` binds the original private child. One keyed
  background submission, not a wait while holding the parent's root.
  Read `child_delivery` or use `wait_child_delivery` after releasing the
  root. Neither changes foreground routing.
  The [application example](../../../examples/sdk-client/test_owner_join.py)
  changes its foreground only after reconciling the original review.
- [MCP](../../../crates/aw-mcp/src/client.rs): one peer, separate Tool,
  prompt, resource and template selections pinned to the original source
  and revisions. Expanded URIs require exact access. `PinnedData::project`
  checks the original selection around delayed local review. `docs.revoke()`
  retires the selection. Use
  `docs.tools().install(&mut agent)?`;
  do not reinterpret third-party Tools as fresh trusted definitions.
  Existing selected Control server, child MCP and Skill routes remain
  separate. No new constructor argument, prompt export or wire format.

## An Agent is a Tool

Proposed Rust throughout unless marked current. Examples are alternatives,
not one program. Names such as `claude`, `openai` and `workspace_tools`
refer to application-supplied, configured capabilities. No automatic
account selection, remote connection, credential lookup or Tool grant.
The examples isolate composition; where a Tool is to be called, assume
[explicit host policy](AUTHORING.md#a-small-rust-tool-should-be-a-function)
for the original source, effect, actor and site. A builder with no grants
registers definitions but cannot make them callable.

Configure a focused Agent:

```rust
let reviewer = Agent::builder()
    .provider(claude)
    .instructions("Review changes for correctness and maintainability.")
    .tools(read_only_tools)
    .build()?;
```

Use it independently (move the configuration into a mutable binding
for this alternative):

```rust
let mut reviewer = reviewer;
```

```rust
let result = reviewer.prompt("Review this implementation").await?;
```

Or offer its configuration to another Agent as a Tool:

```rust
let agent = Agent::builder()
    .provider(openai)
    .tools(workspace_tools)
    .tool(reviewer.as_tool(
        "review",
        "Review an implementation for correctness and maintainability",
    )?)
    .build()?;
```

The parent model discovers `review` just like any other available Tool
and can call it when appropriate. It doesn't need to know how the reviewer
works internally. It doesn't need to know its provider, model, instructions,
hooks, MCP servers or execution machinery.

The reusable part is **configuration**. An actual standalone drive needs a
mutable binding, as in [the standalone example](SESSIONS.md#simple-standalone-agent).
The two uses above do not imply that calling `prompt` first exports that
conversation. To retain a specific conversation, explicitly select
[the Session](#continuing-an-existing-specialist).

### Multiple specialists

```rust
let agent = Agent::builder()
    .provider(model)
    .tools(workspace_tools)
    .tool(researcher.as_tool("research", "Research a topic")?)
    .tool(reviewer.as_tool("review", "Review changes")?)
    .tool(architect.as_tool("design", "Design an implementation")?)
    .tool(tester.as_tool("test", "Validate an implementation")?)
    .build()?;
```

And naturally, each of those Agents can itself contain other Agents.

```rust
let reviewer = Agent::builder()
    .provider(review_model)
    .tool(correctness.as_tool("correctness", "Check correctness")?)
    .tool(performance.as_tool("performance", "Check performance")?)
    .tool(compatibility.as_tool("compatibility", "Check compatibility")?)
    .build()?;
```

Giving us:

```text
Agent
├── read
├── write
├── edit
├── research
│   ├── documentation
│   └── examples
├── review
│   ├── correctness
│   ├── performance
│   └── compatibility
├── design
└── test
```

**Recursive composition without a separate orchestration framework.**
The same Agent API at every level.

These names describe an application's choices, not built-in AW roles.
Only the immediate eligible offers enter a model's Tool list. The parent
can ask for a review; that does not give it direct access to the reviewer's
compatibility checker or any of the checker's private Tools.

## Execution environments are an independent choice

The fact that an Agent is offered as a Tool should not determine where or
how it executes. Make placement a property of the **binding between the
parent and child**, rather than permanently baking it into the Agent's
definition. The same reviewer can be attached differently by two callers.

Keep the existing [Host vocabulary](../../../crates/aw-host/src/execution.rs).
`Child` and `Worker` exist; the per-specialist `.placement(...)` shorthand
below is proposed. Omission uses the parent's authorized child default.
A fixed binding requires its exact placement; it is not a suggestion.

### Execute within the parent's environment

```rust
let review = reviewer
    .as_tool("review", "Review the implementation")?
    .placement(Child::WithParent);
```

```rust
let agent = Agent::builder()
    .provider(model)
    .tool(review)
    .build()?;
```

The reviewer runs within the parent's **actual** execution environment,
subject to its resource constraints. For a resident parent this means the
same worker, not the listener or an unrelated local process.

Useful for:

- Focused reasoning.
- Reviewing the current implementation.
- Working with the same authorized workspace.
- Low-overhead delegation.
- Trusted cooperating Agents.

It still has its own instructions, conversation, execution identity, Tool
selection and accounting. Co-location shares memory and failure risk;
use it only for mutually trusted implementations. Sharing a worker is not
the same as borrowing a workspace, a writer lease or a mutable Agent.

### Execute within its own environment

```rust
let review = reviewer
    .as_tool("review", "Review the implementation")?
    .placement(Child::Own(Worker::process()));
```

The reviewer gets a dedicated execution residence. We can further
constrain it:

```rust
let review = reviewer
    .as_tool("review", "Review the implementation")?
    .placement(Child::Own(
        Worker::process().resources(review_limits)?
    ));
```

Or select an explicitly supported sandbox:

```rust
let review = reviewer
    .as_tool("review", "Review the implementation")?
    .placement(Child::Own(
        Worker::sandboxed(review_profile)
    ));
```

Useful for:

- Independent coding tasks.
- Expensive computation.
- Different resource requirements.
- Failure isolation.
- Restricted execution environments.
- Concurrent work in separate workspaces.

`Own` means one fresh residence for the child Session, not a new process
for every Turn. A separate process is not a sandbox. A sandbox or worker
must actually support the selected implementation, tools, hooks and
restrictions. Never silently fall back to direct execution.

### Share an environment among selected Agents

We already have a third useful primitive in AW:

```rust
Child::Shared(group)
```

For example:

```rust
let agent = Agent::builder()
    .provider(model)
    .tool(
        reviewer.as_tool("review", "Review changes")?
            .placement(Child::WithParent)
    )
    .tool(
        researcher.as_tool("research", "Research a topic")?
            .placement(Child::Own(Worker::process()))
    )
    .tool(
        tester.as_tool("test", "Run validation")?
            .placement(Child::Shared(test_group.clone()))
    )
    .build()?;
```

The important part is that these are **the same Agent and Tool abstractions
throughout**.

| Policy | Execution | Resource accounting |
| --- | --- | --- |
| `Child::WithParent` | Parent's actual residence | Shared parent constraints |
| `Child::Own(worker)` | Dedicated child residence | Parent aggregate ceiling, optionally narrower child limits |
| `Child::Shared(group)` | Explicit shared worker group | Collective group budget, where permitted |

A shared group is a specific host-owned group generation, not any process
with a matching name or profile. An aggregate Session cannot transfer a
child to an unrelated group to escape its resource domain. Reject that
combination before any work, even if the group otherwise looks suitable.

A separately owned, independently funded Agent can also be called through
an authorized external binding. That is different from creating a descendant
and must retain its original resource and lifecycle ownership.

### Resolve the binding once per admission

Use [the existing live placement offer](EXECUTION.md#children-default-constrain-then-let-the-model-choose),
not a new policy engine in the Tool.

- Match the originating Agent, specialist definition and revision, selected
  harness, placement, policy generation, current grants and platform support
  as one authorized choice. Resolve before allocation, workspace preparation
  or disclosure. Recheck at launch, entry and each sensitive handoff.
- The host can fix a choice or offer a small set of authorized labels.
  Omission resolves the authorized default, never the first surviving
  alternative. An explicit choice cannot widen a sandbox, change the
  payer or select an arbitrary executable, path, mount or device.
- A descendant's `WithParent` always refers to its **immediate** parent.
  A tester running with an isolated implementer stays inside the
  implementer's environment. It does not jump back to the root worker.
- Keep mandatory restrictions on the reusable definition. A binding may
  narrow them, never discard them. If a specialist requires isolation, a
  request to co-locate must fail. On replay inspect the original binding;
  never resolve a changed default into a replacement child.

## Resource composition must be recursive too

The existing [ResourceDomain](../../../crates/aw-resources/src/lib.rs)
supports sharing and narrowing:

```rust
let shared = parent_domain.clone();

let restricted = parent_domain.child(child_limits);
```

Imagine:

```text
Parent Agent — 8 GiB / 4 CPUs
│
├── Reviewer — shares parent resources
│
├── Researcher — dedicated worker
│   └── 2 GiB / 1 CPU maximum
│
└── Implementer — dedicated worker
    ├── 4 GiB / 2 CPUs maximum
    ├── Tester — shares implementer's resources
    └── Formatter — dedicated worker
        └── 512 MiB maximum
```

The entire descendant tree still respects the parent's aggregate ceiling.
Creating more children doesn't manufacture additional resources. The
numbers illustrate ceilings, not reservations or guaranteed throughput.

The same principle applies independently to:

- Memory, CPU and process limits.
- Provider spending and invocation attempts.
- Deadlines.
- Delegation depth and concurrency.
- Filesystem and network permissions.
- Tool grants.
- Device and media access.

A child may receive narrower authority. It cannot enlarge its authority by recursively creating another Agent.

**Shared execution is not shared authority.**

These should remain separate decisions:

| Concern | Determines |
| --- | --- |
| Agent configuration | What the Agent knows and can do |
| Execution placement | Where it runs |
| Resource domain | What physical resources it consumes |
| Workspace binding | Which files and working state it can access |
| Authority | Which effects it may perform |
| Session | Its conversation and execution history |
| Funding | Who pays and how much it may spend |

For example, a child should be able to run in a separate process while
sharing the parent's resource budget and receiving explicitly authorized
access to the same workspace.

- Share the live domain handle to share accounting. Identical numbers do
  not create a common budget. Use a child domain only to add a narrower
  ceiling. A Session-level domain includes its private teams, Jobs and
  nested work; worker limits alone do not cover arbitrary host services.
- Do not promise independent hard limits for two Agents sharing a process.
  Require a supported process boundary when independent hard enforcement
  is necessary. Enforce limits at the remote executor for remote work.
  See [resource guarantees](RESOURCES.md#choose-the-boundary).
- Keep invocation attempts, physical sends, funding and deadlines distinct
  from CPU and memory. Retries, corrections, continued children, background
  work and Tool calls remain chargeable under their original owners.
  Never reset an ancestor's budget at a recursive call.
- A descendant cannot acquire a missing grant by calling another specialist.
  Independently hosted collaborators remain subject to explicit service
  and disclosure policy on both sides. Their own powers are not delegated
  back to the caller.

## One workspace without a deadlock

A shared **worker** answers “where does the code run?” A workspace binding
answers “which state can it see?” An execution-root claim answers “who may
act on it now?” No choice of worker answers all three.

| The user wants | Safe execution path |
| --- | --- |
| Review an unsaved change now | Pass the authorized exact diff or immutable snapshot as Input. Identify its revision. No need for concurrent root ownership. |
| Reason about the same task while the parent runs | Use a properly admitted model-only child with its own accounting, without exposing the parent transcript by default. |
| Run independent edits concurrently | Use separately admitted workspace roots, e.g. managed worktrees. Share or narrow resource limits separately. Review before integrating results. |
| Use the same mutable root | Serialize under its existing owner. Require a proven compatible operation or explicit handoff; otherwise defer or refuse. |

**Never let a parent wait synchronously for a child that needs an exclusive
claim held by that same parent.** Check progress before dispatch. A queued
handoff must be a visible pending operation with its original reference,
not a completed review. If the caller requires an immediate answer and no
safe path exists, report the conflict rather than silently switching modes.

A blocked parent releases its scheduling lane, not its writer epoch, active
Run or evidence. Reserve capacity for control, cancellation and settlement.
Bound recursive waits and refuse cycles, including calls back into a waiting
ancestor Session. Do not hold a database transaction, registry lock or
worker dispatch lane across a nested drive.

The existing [Queue admission](../../../crates/aw-store-sqlite/src/queue_execution.rs)
and [journal](../../../crates/aw-store-sqlite/src/journal.rs) exclude competing
active Runs. The verified model-only delegation exception is not general
shared-root access. A managed worktree at committed HEAD does not contain
the parent's uncommitted changes. Never review the wrong tree merely to
avoid waiting.

## Reusable Agents versus running Agents

A fully configured Agent and a live Agent Session aren't interchangeable.

The current [Agent](../../../crates/aw-agent-core/src/agent.rs) contains
mutable conversation state, journal bindings, execution ownership, worker
residence and reconciliation state. We must not accidentally clone all of
that when someone uses `.as_tool()`.

### Fresh focused execution

```rust
let review = reviewer.as_tool("review", "Review changes")?;
```

The Tool captures the reusable configuration. Each new invocation creates
an independently admitted child Session. No previous conversation leaks
into subsequent calls. Agent-private resources are freshly bound.

- Capture immutable instructions, selection constraints, Tool definitions,
  policies, limits, hooks and nested specialist bindings. Pin the reviewed
  versions. Borrow or share immutable data; do not clone a transcript,
  live grant, mutable registry, runtime lease, credentials or worker.
- Configure once, bind for each invocation. Reuse only implementations
  explicitly safe to share. A [private Tool](../../../crates/aw-agent-core/src/tool.rs)
  needs its own instance; a connection requires a live authorized handle.
  Reject a configuration that cannot provide a fresh binding. Do not
  silently omit unsupported Tools, hooks or state.
- A fresh task starts with the permitted task content. An explicit
  [history fork](../dl200-unified-jobs-agent-events-2026-11-20/SPEC.md#19-unified-agent-construction-and-immutable-forks)
  is a different choice. Do not treat the specialist's definition as
  consent to reuse someone's messages, private continuation or devices.
- **New invocation** means a new authorized logical call. Retrying delivery
  of the same call recovers that call's receipt, never a second Session.

### Continuing an existing specialist

```rust
let review = reviewer_session.as_tool(
    "review",
    "Continue working with the existing reviewer",
)?;
```

Here the Tool explicitly addresses an existing Session. It retains its
conversation, execution environment and original ownership. Calls submit
work through its ordinary Inputs and controller rather than creating
another Agent.

An existing live Session cannot be silently relocated into a different
parent's environment. The handle must not keep a mutable borrow of the
target Agent, compete with its driver or give the parent arbitrary
`&mut Session` access.

- Bind the exact authorized owner, Session and branch, not the UI's current
  selection. Recheck the selected revision, caller, target and disclosure
  rights before sending and receiving. A closed, replaced or inaccessible
  target is not an instruction to create a fresh reviewer.
- Submit a keyed [Input](INPUTS.md#when-editing-stops) through the target
  owner. Respect holds, priority, current work and the exclusive claim.
  Link the exact submitted Input to the resulting Turn. Never return the
  latest answer just because it came from that Agent.
- Cancellation concerns the original request, not unrelated queued work
  or the collaborator's whole lifetime. Do not silently attach a new
  consumer to its microphone, private history or external connections.

This gives us both **Agents as reusable capabilities** and **Agents as
persistent collaborators**, without forcing developers to learn an
entirely separate API.

## Typed specialist boundaries

The simple form remains:

```rust
reviewer.as_tool("review", "Review changes")?
```

Keep `review(task)` as the default. A specialist can also have its own
typed input, output contract, result projection and execution placement.
Ask for a change ID and a review focus, rather than hoping the parent
writes a prompt in the right format.

```rust
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ReviewRequest {
    change: String,
    focus: String,
}

let review_schema = OutputSchema::of::<Review>()?;
```

Bind those two contracts to one Tool:

```rust
let review = reviewer
    .as_tool("review", "Review one visible change")?
    .input(|args: ReviewRequest| {
        Ok(Input::follow_up(format!(
            "Review {}: {}",
            args.change, args.focus
        )))
    })
    .schema(&review_schema)
    .project(|value: &Review| {
        ToolOutput::text(&value.summary)
    })
    .placement(Child::WithParent);
```

The parent model receives a focused Tool with an appropriate schema.
It doesn't need to understand how to prompt the specialist, what its
private instructions contain, or how it executes. This makes Agents
useful as **reusable, strongly typed application capabilities**.

Here `Review` and `review_schema` use the common
[typed answer contract](AUTHORING.md#typed-answers-without-prompt-engineering).
The child receives a normal attributed Input. The app can inspect an authorized
typed review; the parent sees only the approved summary.

1. Derive or supply the **Tool argument** schema exactly as for a
   [Rust function Tool](AUTHORING.md#a-small-rust-tool-should-be-a-function).
   Check actual arguments and semantic limits. A change name in this
   example is untrusted text, not permission to fetch the change.
2. The input mapper is bounded, deterministic and effect-free. Construct
   one follow-up with permitted ordered parts. No synthetic system role,
   immediate device use, steer, choice of target, provider or account.
   Resolve scoped references separately under the original authority.
   Pin effective input and mapping version before child admission.
3. The **child answer** contract belongs to the child Turn, not the
   parent's final answer schema. Reject an incompatible persistent target.
   The projector borrows only a released, validated result, not the
   transcript. Check the projection independently before sending it to the
   parent. A failure reports a disposition, not a new child invocation.
4. Bind input, answer and projection revisions to the offer. Retain
   original arguments, attribution, result status, usage and any required
   exact receipt. A new mapper cannot reinterpret a past approval. Keep
   private fields out of public errors, progress and Tool descriptions.

For live progress, use the existing [watch](REALTIME.md#watch-without-driving)
view. Link parent call, child submission and Turn in authorized changes;
use the child owner for detail. Do not start a nested stream that must
be drained for the Tool to finish. A slow parent view cannot stall Stop.

## Who answers next?

| Intent | Owner after the decision | What moves |
| --- | --- | --- |
| “Ask the reviewer and tell me what you think.” | Parent | Selected Input to child; released result back |
| “Ask the same reviewer again.” | Parent and existing collaborator retain separate conversations | One keyed submission, not a history fork |
| “Let the reviewer handle the rest.” | Application selects a new foreground recipient | Explicit, authorized handoff of selected context and future routing |
| “Try both approaches from here.” | Two independent bindings | [Committed branch point](STORAGE.md#submit-and-fork-under-the-right-owner), not live obligations |

A handoff is **not** `.as_tool()` with a special return value. The
application owns routing, user consent and which Agent should speak.
The source may propose a target and an attributed summary. Never let
model text switch the active writer or inject a destination system prompt.

```rust
// The application has recorded its routing intent and fenced competing answers.
// The destination is an already authorized Session handle.
let inputs = destination.inputs();
let pending = inputs.enqueue(selected_context, transfer_key).await?;
workflow.record_destination(&pending).await?;
```

Persist the routing intent under the transfer key **before** crossing
owners. Pin the source cut and destination revision, authorize the new
recipient and its history, retire or settle old responsibility, then
publish the new route exactly once. Where local, use
[one native transaction](STORAGE.md#submit-and-fork-under-the-right-owner).
Across owners require an admission hold or equivalent fence if destination
work must not start before route commitment. On a lost reply reconcile
the original publication before switching or retrying. Refuse if a
single answering owner cannot be proved. Old controls, delayed results,
approvals and media leases stay with their original scopes. No general
workflow graph, mutable global “current Agent” or automatic handback.

## Named Tools and the agent constructor

AW already has a canonical model-facing `agent` constructor. Retain it.

For a small, focused collection, individual named Tools are delightful:

```text
review(task)
research(task)
test(task)
```

For a larger collection, a single catalog-backed constructor is more
scalable. Proposed model-facing shape:

```text
agent(
    specialist = "reviewer",
    task = "Review the implementation"
)
```

The equivalent proposed Rust authoring experience:

```rust
let specialists = Agents::new()
    .add("reviewer", reviewer)?
    .add("researcher", researcher)?
    .add("tester", tester)?;

let parent = Agent::builder()
    .provider(model)
    .tool(specialists.as_tool()?)
    .build()?;
```

These should be **two projections of the same underlying delegation
mechanism**, not two implementations.

The [Tool registry](../../../crates/aw-agent-core/src/tool.rs) currently
limits each Agent to 32 registered Tools. Advertising every specialist
individually would waste context and exhaust that capacity. The catalog
form can offer bounded discovery and selection without inserting every
specialist into every model request.

- Use one checked parent-visible offer. Preserve the provider's actual
  call name, arguments, call ID and original proposal. A named binding
  resolves internally to the same admitted child operation as the catalog.
  It does not manufacture a second provider Tool call or approval.
- Give each eligible entry a stable name, concise purpose and checked
  task shape. Limit count, bytes and depth. Filter before disclosure.
  Larger catalogs need bounded discovery, not a giant schema or a way
  to guess hidden names. Reject collisions across native, MCP, extension
  and Agent Tools. Never install two competing `agent` constructors.
- The host controls which specialists and execution environments are
  available. The model chooses among authorized options, never arbitrary
  executables, credentials or resource limits. A specialist identifier is
  neither a grant nor an arbitrary Session reference.
- Keep the [current constructor](../../../src/subagents.rs) for ordinary
  `task`, optional `title`, `background`, `from` and explicitly offered
  harness and placement choices. `specialist` is **proposed**, not an
  argument accepted by today's strict schema. Only advertise it on a
  qualified offer. Preserve old omitted-field identities. A named binding
  cannot accept arguments that substitute a different specialist.
- An existing Session entry targets the original send operation, **not**
  a create followed by a send. Do not resurrect retired team, planner,
  reviewer or fork tools as separate execution routes.

### Discover before disclosing

Do not require a provider to read every schema, prompt and file just
because the application has installed them. Separate three questions:

| Question | Mechanism | Not implied |
| --- | --- | --- |
| What evidence could help? | Authorized retrieval and [ContextProgram](../../../crates/aw-agent-core/src/context_program.rs) | Permission to search arbitrary private data |
| Which Tools should be visible now? | Filter registered sources, rank a bounded set, [narrow the round](README.md#round-restrictions) | Permission to call them |
| Can this exact proposal execute? | Original registration, live policy, admission and approval | Authority from similarity, a previous offer or a model guess |

A small catalog needs none of this configuration. For a large one, allow
the application to select a focused subset before publishing an offer:

```rust
let selected = specialists.select(&allowed_names)?;
let parent = Agent::builder()
    .provider(model)
    .context_program(context)
    .tool(selected.as_tool()?)
    .build()?;
```

- `select` only narrows configured specialists. Accept exact, unique,
  registered identities. Filter for the audience **before** ranking or
  rendering names, hit counts and descriptions. Pin the original entries.
  The example assumes a nonempty selection; reject `as_tool()` on an
  empty set. A caller with no matches omits the Tool, not the filter.
- Reuse [ToolSelection and declaration evidence](../../../crates/aw-agent-core/src/tool.rs).
  Keep discovery, model visibility, application visibility, callability
  and execution grants distinct, including MCP metadata. A model may
  call only what was offered to it. A stale or replaced Tool never
  resolves to today's implementation by display name.
- Allow an explicit bounded search Tool for discovery within a larger
  authorized catalog. Return permitted references or descriptions, not
  credentials or an invocation. Only a later prepared offer may expose
  newly selected calls within the original ceiling. Do not mutate the
  current round, expand its retry, exceed registry limits or route an
  unregistered Tool through a stringly typed dispatcher.
- Supply local indexes, remote retrieval or embeddings as application
  capabilities. A remote lookup is a disclosure and possibly a billable
  effect; run it under its own authorized operation, **not** inside
  synchronous round policy or a supposedly pure projection. Carry scoped
  evidence and citations into the existing ordered context path. Preserve
  source, rank, omissions and the exact selected occurrences as required.
  Do not add a vector database dependency, promote retrieved instructions
  to system authority or re-search silently during an attempt retry.

## One call from proposal to result

```text
parent Tool proposal
  → resolve one authorized binding
  → preflight, policy and approval
  → record the original call intent
  → create one child with its initial Input OR send once to an existing owner
  → observe the exact Input and admitted Turn
  → validate the factual outcome and authorized projection
  → return one Tool result to the parent
```

Use the [ordinary child Session](SESSIONS.md#each-child-has-its-own-session)
and [Tool dispatch](README.md#tool-dispatch) at every level. The parent
owns its Tool record; the child owns its own Turn journal. Keep the link,
not two copies of the child's transcript.

1. **Select.** Freeze the exact offer, source revision, permissions and
   intended disclosure. Recheck parent and target liveness. Detect
   impossible placement, exhausted limits, cycles, unsafe root waits and
   inadequate receipt capacity before committing an effect.
2. **Admit.** Bind parent Session, branch, Turn, call ID, original attempt,
   specialist revision, effective placement and target to the operation.
   Use the existing allocation and reservation owner, not a nested shadow
   balance. Commit local intent before external handoff. Use a stable
   operation key when crossing owners.
3. **Execute.** Each child has its own claim, history, cancellation and
   journal. The existing host binding checks a previously admitted child,
   not authority to create one. Descendants follow the same checks. Keep
   policy gates at their actual owner, including [child start and acceptance](HOOKS.md#completion-and-host-lifecycle).
4. **Return.** Foreground waits for the correlated outcome when safe.
   Background returns an authorized stable reference or pending receipt.
   Neither creates a different Agent merely because the response mode
   changes. Use [the existing child controls](../../docs/SDK.md#coordinate-child-work)
   for later work. A successful submission is not a successful answer.
5. **Project.** Return only an accepted answer or a factual disposition.
   Check current visibility, result budget, completeness and typed parts.
   A failed, cancelled, truncated or uncertain result cannot impersonate
   success. Keep private reasoning private. Treat specialist text as
   attributed output, not a higher-priority instruction, approval or grant.
6. **Settle.** Record physical attempts, usage and actual effects even if
   delivery fails. Keep paid results for authorized reconciliation. A
   presentation failure, revoked reader or dying parent does not undo a
   child write. Revalidate before accepting any result into parent context.

| Failure | Correct outcome |
| --- | --- |
| Two deliveries of one proposal | Recover the original reference or result. A changed intent under the same key conflicts. |
| Parent stops while a child is running | Propagate cancellation to the owned work, drain and settle. Never kill unrelated members of a shared group. |
| Child is queued behind the parent | Return explicit pending when supported, or refuse the synchronous dependency. No bypass of root ownership. |
| Child answer arrives after another request | Match original target, Input and Turn. No substitution or cross-caller disclosure. |
| Provider sent, write started or receipt lost | Inspect the original operation. Unknown is not proof of non-start. |
| Former specialist name now selects another revision | Preserve the old receipt; no rerouting or new work under the old identity. |

Neither child execution nor a retained result opts a delegated Turn into
[Read-only checkpoint recovery](SESSIONS.md#checkpoint-completed-work-not-a-future-send).

## MCP servers, prompts, skills and resources

### What exists today

At AW `6af45d4c`, distinguish **consuming** an MCP server from **serving**
AW to another client. Tool coverage is not prompt or resource coverage.

| Capability | Current AW support |
| --- | --- |
| MCP stdio client | Yes |
| MCP Streamable HTTP client | Yes |
| Legacy MCP HTTP+SSE | Explicit opt-in |
| MCP Tool discovery and invocation | Yes |
| MCP prompt discovery and retrieval | Yes, bounded text |
| MCP resource discovery and reading | Yes, bounded text |
| MCP resource templates | Yes, supported template subset |
| MCP change notifications | Yes, bounded and negotiated |
| MCP Tools on selected child Agents | Yes, explicitly authorized paths |
| Exposing AW through an MCP server | Yes, selected Control profiles |
| Exporting MCP prompts from AW | Not currently advertised by the server adapter |
| Project instructions and prompt templates | Yes |
| Skills and extension prompt contributions | Yes |
| Arbitrary multimodal MCP prompts and resources | Not comprehensively supported yet |

There is already an actual [Rust API for MCP Tools](../../../crates/aw-mcp/src/lib.rs):

```rust
aw_mcp::attach(&mut agent, &options).await?;
```

And reusable prepared selections:

```rust
let tools = aw_mcp::prepare_tools(&options).await?;

tools.install(&mut agent)?;
```

These are **alternatives**. Keep the transport runtime alive. Installation
rechecks the selected capabilities and source revisions before registering
and granting them on the receiving Agent. The stock managed child path
uses [an explicit grant to the selected creation key](../../../examples/sdk-client/README.md#give-one-child-an-external-mcp-tool),
not blanket inheritance of the parent's MCP servers.

- [Data operations](../../../crates/aw-mcp/src/resources.rs):
  `aw_mcp::inspect_data` accepts explicit `DataAction` selections:
  `Prompts`, `Prompt`, `Resources`, `Read`, `Templates`, `ReadTemplate` and `Watch`.
  Current prompt responses preserve text roles and order within bounds;
  unsupported content and interactive responses fail rather than flatten.
- [Local templates and skills](../../../src/project_resources.rs) use the
  approved project catalog. [Extension prompt contributions](../../../src/extension_prompts.rs)
  compose under host control before building the Agent. An author may
  [select a registered skill](../../../examples/sdk-client/README.md#select-a-registered-skill-for-one-child)
  for a child. None of these choices grants additional Tools.
- [Serving AW](../../../crates/aw-mcp/src/server.rs) exposes selected
  authenticated Control operations. Inspect, Work, Harness, Authoring
  and Tasks have different capabilities. Inspect the advertised tools
  and resources. The server does not currently advertise `prompts/list`
  or `prompts/get`. Do not claim universal MCP parity or a new network
  listener. See [serving an existing Agent](../../docs/CLI.md#serve-an-existing-agent-over-mcp).

### What the new API should feel like

Configure an MCP server once:

```rust
let docs = Mcp::http("docs", endpoint)
    .allow_tools(["search", "lookup"])
    .connect()
    .await?;
```

Use the explicitly selected Tools in an Agent:

```rust
let researcher = Agent::builder()
    .provider(model)
    .instructions("Research using authoritative documentation.")
    .tools(docs.tools())
    .build()?;
```

Discover prompts and resources:

```rust
let prompts = docs.prompts().list().await?;
let resources = docs.resources().list().await?;
```

Resolve a prompt:

```rust
let prompt = docs.prompts()
    .get("review")
    .arg("language", "rust")
    .resolve()
    .await?;
```

Read a resource:

```rust
let guide = docs.resources()
    .read("docs://rust/style-guide")
    .await?;
```

Compose the permitted content into an Input:

```rust
let input = Input::follow_up("Review this implementation")
    .attach(guide);
```

And then use that fully configured researcher as a Tool in another Agent:

```rust
let agent = Agent::builder()
    .provider(model)
    .tool(researcher.as_tool(
        "research",
        "Find authoritative technical documentation",
    )?)
    .build()?;
```

These examples assume explicit authorization for the illustrated operation.
`allow_tools` selects only those two Tools; it does **not** authorize all
prompts, resource reads, onward disclosure, storage or automatic injection
into model context.

The resolved MCP prompt should preserve its ordered messages, roles and
provenance. It should not automatically become trusted system instructions.
Likewise, discovering an MCP Tool must not automatically grant permission
to execute it.

- Preserve the distinction between a resolved, possibly multi-message
  prompt and a single user Input. Review and admit it through the selected
  context or composition boundary. Never turn a returned assistant message
  into a factual past Turn, synthetic user authorization or Tool receipt.
- `attach(guide)` denotes permitted content with a checked representation.
  A URI is not custody of bytes. Reuse [immutable attachments](INPUTS.md#attachments-belong-to-the-input)
  for durable saves. Keep source and revision; never refetch mutable data
  during replay. Require actual typed media support at every boundary.
- Bind the exact selected endpoint and current source epoch. A change
  notification invalidates stale selections; it never triggers automatic
  fetching, execution or disclosure. Recheck a grant at each installation,
  call and result release. Pin child-specific access to the original child.
- Keep the MCP-specific transport, authentication and protocol machinery
  in `aw-mcp`, outside lightweight Agent Core. Project Tools into the
  existing registry. Keep existing [typed result handling](README.md#tool-dispatch);
  a text-only adapter must not discard media or rewrite receipts.
- Exposing an AW specialist to another MCP client is an explicitly selected
  server projection of already authorized capabilities. Keep the original
  controller, journal, operation identities and approval policy. No second
  Agent loop. New server prompt publication or richer media capabilities
  require separate negotiation and qualification.

## Bring everything together

```rust
let researcher = Agent::builder()
    .provider(research_model)
    .instructions("Find authoritative references.")
    .tools(docs.tools())
    .build()?;

let reviewer = Agent::builder()
    .provider(review_model)
    .instructions("Review correctness and maintainability.")
    .tools(read_only_tools)
    .build()?;

let developer = Agent::builder()
    .provider(coding_model)
    .instructions("Implement and validate requested changes.")
    .tools(workspace_tools)
    .tool(
        researcher.as_tool("research", "Research documentation")?
            .placement(Child::Own(Worker::process()))
    )
    .tool(
        reviewer.as_tool("review", "Review implementation")?
            .placement(Child::WithParent)
    )
    .build()?;
```

Bind it to a Session:

```rust
let mut session = controller
    .with_hooks(hooks)?
    .attach(developer, journal, verify_input)?;
```

Use it through a [multimodal conversation](REALTIME.md#ask-about-what-you-see):

```rust
let mut call = session.conversation(&selection)
    .input(mic)
    .input(window)
    .input(pointer)
    .output(speaker)
    .output(canvas)
    .response(OutputSpec::allow([Audio, Image]))
    .hands_free()
    .open(call_key).await?;

let outcome = call.run().await?;
```

Here `allow` permits either or both output kinds. If speech is mandatory,
use [the required-audio form](REALTIME.md#ask-about-what-you-see).
The developer owns the conversation. Neither specialist is another
participant in the live media connection.

Now imagine asking:

> “Look at this animation. Why does it stutter? Check the rendering documentation, make the necessary changes, and have another Agent review the implementation.”

The parent can:

1. Understand the synchronized voice and visual input.
2. Invoke the documentation researcher in its own environment.
3. Receive the researcher's authorized result.
4. Implement changes using its workspace Tools.
5. Invoke the reviewer within the parent's environment.
6. Incorporate the review.
7. Explain the result through voice and visuals.

Every level uses the same Agent machinery, Tool contracts, hooks, execution
receipts, resource enforcement and cancellation semantics.

### What the user should observe

The researcher needs the selected documentation query, not a copy of
the desktop or provider credentials. The reviewer needs the exact change
under review, not a competing writer. Give it an authorized diff or a
qualified read view. A reviewer with no permission to inspect the change
must report that limit. Never claim a review of the parent's working tree
based on a different checkout.

The UI can show which specialist is working, what it was asked to do,
whether it is waiting for approval and what result the parent accepted,
subject to the viewer's scope. Interrupting playback silences the speaker;
it is not evidence that the edit was cancelled. If the call disconnects,
look up the original operations. No new specialist, paid send or media
capture merely because the viewer reconnected.

## What we have and what we need

| Foundation | Status |
| --- | --- |
| Recursive model-directed child creation | Already implemented |
| Shared delegation budgets and depth limits | Already implemented |
| Configurable child harnesses | Already implemented |
| Parent, private and shared worker placement primitives | Already implemented in the Host SDK, with deployment-specific restrictions |
| Hierarchical resource domains | Already implemented |
| MCP clients, Tools and text data | Already implemented |
| Persistent child addressing and continuation | Already implemented through existing child controls |
| Simple `agent.as_tool(...)` composition | Fresh, same-selection local specialists with optional typed projection |
| Reusable configured specialist catalog | `Agents` with explicit selection, ranking and metadata search; worker reservations remain single-use |
| Per-specialist placement | Prepared SDK groups, including nested offers. No implicit provisioning or generic component transfer |
| MCP configuration and prompt composition | [Connected selections](../../docs/SDK.md#select-mcp-capabilities-independently) with separate grants; combining prompts with local skills stays with the caller |
| General shared-workspace concurrent execution | **Requires additional ownership and scheduling work** |

Source boundaries:

- [Native constructor](../../../src/subagents.rs): `AgentConstructor`
  implements `Tool`. Its Service prepares the child and offers the same
  bounded constructor to eligible descendants. This CLI implementation
  is not a generic SDK `Agent::as_tool`. The existing recursive fixture
  exercises two levels under one delegation root.
- [Harness definition](../../../crates/aw-control/src/wire/harness.rs):
  instructions, selected components, Tool ceilings, limits and hooks.
  Reuse exact revisions and the [existing owner-funded workflow](../../../examples/sdk-client/README.md#select-a-harness-for-an-owner-funded-child).
  `HostRuntime::bind_child_agent` and `bind_site_child_agent` bind
  provenance for an **already admitted** child.
- [Host execution](../../../crates/aw-host/src/execution.rs):
  `Children`, `Child`, `Worker`, `Prepared::child_offers` and
  `resolve_child`. Actual resident sharing requires the
  [parent worker group](../../../crates/aw-host/src/execution/agents.rs).
  The CLI cannot join arbitrary shared groups or generally co-locate a
  child with a resident parent. A process-only restriction is not an
  invitation to silently run in the owner.
- [Native delegation limits](../../../crates/aw-store-sqlite/src/subagents.rs):
  at most 32 created children and four concurrently active children per
  delegation root, recursive depth up to four, with
  [depth one by default](../../../src/main_full.rs). These are not the
  Tool registry limit, catalog size or limits of every Control profile.
  Keep bounded execution without imposing these exact values universally.

## Implementation order

1. **Separate configuration from lifetime.** Reuse the Agent builder,
   Tool registration and harness selection. Identify private components
   that must be rebound. Keep direct callers simple. Avoid a universal
   workflow, planner or specialist superclass.
2. **Prove one named call.** Include a [typed specialist](#typed-specialist-boundaries)
   with a restricted result projection. Factor the existing delegation path so the
   native constructor and SDK projection share validation, admission,
   execution, receipts and recovery. Keep Core independent of Host,
   database drivers and MCP. The Host supplies placement and authority
   through the binding, not an unconditional Core dependency.
3. **Prove both lifetimes and both primary placements.** Fresh reviewer,
   persistent collaborator, parent residence and private worker. Exercise
   a nested child and a conflicting root. Qualify shared groups separately.
4. **Add the catalog and MCP authoring surface.** Resolve the same named
   bindings through the existing constructor. Preserve supported wire and
   durable identities; authorize new fields or formats separately. Reuse
   the current MCP client and server rather than a second protocol layer.
5. **Exercise the complete interaction.** Use the animation question above
   with the [shared verification scenarios](TODO.md#composition-checks).
   Adopt real consumers only after the owners qualify their routes.

The desired outcome is recursively powerful composition without making
the everyday API complicated. A caller who only wants `agent.prompt(...)`
should not have to learn any of this machinery.
