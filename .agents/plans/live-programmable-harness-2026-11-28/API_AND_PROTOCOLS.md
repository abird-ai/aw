# API and protocols — proposed canonical contracts

Date: 2026-11-28
Base: a47492f45813f1e85f85e706e7f33292f0c3e6f0
Status: target implementation specification; native Agent operations, durable candidate metadata, control-v2 stdio and the optional MCP tools adapter are implemented as recorded below. Persistent hosts expose the baseline methods below plus optional creation, close and native activation; in-memory hosts omit durable harness inspection and authoring. Initial frozen native adoption, exact Turn provenance and keyed activation over the same installed components are implemented. Configured Control, attached Rust and MCP reach the original adopted Agent driver. Explicit native preparation supports ordered selected-Hook replacement. Signed checkpoint `f33c8c2` completes focused feature/adapter/Store/dependency checks and adds optional trusted native preparation resolution on the original adopted Agent driver for configured shared Control, attached Rust and MCP. Routing classifier Hook admission now captures exact native scope through its original journal and exposes private original-attempt provenance. Signed planner checkpoint `fa43de2` captures the same native scope against its original parent Turn, with private paid-admission evidence. Signed checkpoint `dfa016a` includes Reviewer, Summary, side/title and original Hook custody. Its reviewer slice reuses that scope under the original policy/evidence owner and extends existing quiescence to unsettled review operations. The Summary continuation binds exact plan-target admission to original ContextFlow custody before Hooks, with private history and indexed target quiescence. Side/title Step admission now captures the original Agent validator and native selection through original auxiliary start/terminal facts, indexed custody and Process recovery. Original Runtime Hook reservations now preserve exact Turn/deadline custody through final receiver verification; the trusted original owner forwards native completion without a wire method. A fenced per-Actor HookCustody projection reports original continuation records without changing their cleanup or release. Signed checkpoint `044d82d` connects the original live close owner to that projection and refuses terminal close while residual custody remains, preserving Closing and original retry. Signed checkpoint `f1ad21c` composes checked native State declarations and typed owner handles through the original registry and snapshot resolver, with exact expected contracts and separate interface/schema versions. Signed checkpoint `c36009d` runs selected native side/title Prompt Hooks after original auxiliary intent, preserving fixed Prompt execution once, the immutable admitted input anchor and original authority/settlement. Signed checkpoint `d0b1fd5` adds typed native InstructionProgram/InstructionProjection authoring through the existing Prompt Hook adapter. Signed checkpoint `ac016eb` binds pending-context captures to original admission; signed `dc7dce8` preserves durable order, repetitions and empty evidence through ContextFlow, archive and replication (Store schema 69). Signed checkpoint `5ee840e` adds native ContextProgram ordering; signed `51ce053` adds explicit selected/discarded partitions under original full-set authority and admission. Signed checkpoint `1a6063b` adds exact bounded UTF-8 prefixes with per-occurrence evidence through Store schema 70, archive v4 and replica v5, retaining legacy full-text representations. Signed checkpoints `ba2caac`, `bfcb442`, `8e8afc4`, `d3cc03a` and `d9ee39d` add checked native Context selection, admitted Context retention, original-loop Strategy, Toolset selection and same-account Route selection. Signed `09e2857` carries typed Tool declaration evidence through original per-attempt admission, journals and recovery, with Store71/JSONL2/archive5/portableAW2/replica6 reader gates. Signed `e5c25dd` exposes scoped borrowed Tool inspection during native Prompt callbacks, retaining original owner/registration proof and current ToolPolicy/Envelope checks. Signed `0897070` forwards explicit optional scopes through typed instruction programs. Signed `cf510a2` adds separately authorized native Prompt visibility restriction before original final declarations/evidence, preserving current authority and monotone composition. Signed `9477781` borrows actual originating invocation declarations at original ToolCall/ToolResult callbacks; current authority still filters each read and mutation stays Prompt-only. Signed checkpoint `3486a5a` adds explicitly scoped read-only ContextProgram Tool metadata before Prompt Hooks, retaining original capture/admission, selected/discarded/prefix evidence and current authority. Signed checkpoint `90c3ff9` retains original runtime generation/host, exact peer grant and cancellation through canonical finite reads and Process tails, preserving original producer proof, budgets, delivery credit and post-close inspection. Signed checkpoint `9db1145` shares configured finite-read validation, rendering, waits and original delivery credit between JobsTool and a public native API qualified through actual Agent admission. Uncommitted typed Through-ACK and Finish share the original Job owner with namespace/cancellation and exact Control commit fencing. Finish explicitly releases unread known-terminal output, preserves all-target validation and factual partial-cleanup/projection outcomes, and refuses in-flight journal transitions. Twenty-three focused tests and strict affected-library/build checks pass; dependency-tree qualification is retained from unchanged manifests. Generic invocation and public callback lifetime remain open. Unchanged handles and component dependencies remain exact; original CAS/replay, current authority and self-MCP busy refusal remain. Broader source selection and later-segment semantics remain open. Concrete State values/CAS/migration, independent policy-guardian/delegated selection, overlapping admitted old/new execution and generalized state/retirement remain targets.
Related: [Design](DESIGN.md), [Foundations](FOUNDATIONS.md),
[Authoring](AUTHORING.md), [Learning and delivery](LEARNING_AND_DELIVERY.md).

This file owns proposed public names, request semantics and adapter rules.
Phase documents reference it; they must not define competing wire contracts.
Implementation may refine Rust placement without changing the semantic contract.
HP-1–3 establish the complete shared contract surface and executable common
foundation. HP-4 onward expand independent component implementations over it.

## 1. Current surfaces versus target

| Surface | Current source | Proposed transition |
|---|---|---|
| Embedded Rust | AgentBuilder, aw-host LocalHost, opt-in Service Agent lifecycle/state, Inputs, exact-Turn Jobs, Observations and original Operations facets | Extend Service through the same original owners |
| Attached IPC | aw-client protocol v1, same-UID Linux socket | Explicit v2 adapter using the shared domain contract |
| Headless stdio | Existing v1 hello/legacy methods plus advertised typed control-v2 discovery, Agent lifecycle/state/access management, staged Inputs, direct send, exact-Turn observation/cancel and operation lookup | Expand the same shared domain contract over existing owners |
| MCP client | aw-mcp consumes external servers | Preserve its role and exact tool authorization |
| MCP server | Optional `aw-mcp/server` tools adapter over the bound `aw-host::Control`; explicit local stdio CLI | Durable candidate authoring and configured compatible activation are implemented; executable shared preparation resolution, remote transports and Tasks remain targets |
| Process Extension | aw-extensions ABI 2 tools/hooks/prompts | Separate successor ABI for scoped full-duplex callbacks |

The three version spaces are independent: AW control API, MCP protocol, and
Process Extension ABI. A matching integer never implies compatibility.
AW control v2 has twenty-six baseline methods on a persistent host, plus trusted
optional creation, close and native activation. In-memory hosts omit durable harness methods. The remaining surface and successor Extension ABI 3 remain targets. Legacy decoders
retain their actual validation and replay behavior.

### Implemented native subset

The initial `aw-host/service` feature exposes `Service`, borrowed `CallContext`
and `Agents`. The facet supports `list/get/edit/admission/access_list/access_set`
with existing Store DTOs, errors and revision rules. The current stdio state
adapter delegates to it while retaining legacy method names and JSON projections.
`Service::inputs(&runtime)` also exposes staged `list/add/edit/delete/send`
using the existing Input DTOs and mutation receipts. Its narrow generic
`InputRuntime` / associated `InputOwner` contracts retain the original live owner
through staging and rollback. Root `HostAgentInputs` delegates to this facade.
This low-level composition takes the trusted runtime route explicitly; the
planned bound SDK uses the already-configured route.

The same `Agents` facet also exposes creation and close through the original host
owners. These are the current native signatures; trusted integration ports and
configuration are re-exported from `aw_host::service`:

```rust
impl Agents<'_> {
    pub fn create<A: AgentActivator + ?Sized>(
        &self,
        context: &CallContext<'_>,
        request_id: &str,
        request: AgentCreateRequest,
        config: AgentCreateConfig<'_>,
        activation: &A,
    ) -> Result<AgentSnapshot>;

    pub fn create_keyed<A: AgentActivator + ?Sized>(
        &self,
        context: &CallContext<'_>,
        operation_key: &str,
        request: AgentCreateRequest,
        config: AgentCreateConfig<'_>,
        activation: &A,
    ) -> Result<AgentSnapshot>;

    pub async fn close<R: AgentCloseRuntime + ?Sized>(
        &self,
        context: &CallContext<'_>,
        reference: &str,
        expected_rev: Option<u64>,
        runtime: &R,
    ) -> Result<AgentSnapshot>;
}
```

| Integration type | Current contract |
|---|---|
| `AgentCreateConfig<'a>` | Borrowed `binding: &'a SessionBinding` and `execution_site: &'a str`; trusted host configuration, no Deserialize |
| `AgentActivator` | `actor() -> &PrincipalId` and `activate(canonical_ref) -> Result<()>`; original post-publication activation, reusing an already-live owner |
| `AgentCreator` | Trusted Send + Sync capability: `caller()`, `current_agent_ref()` and keyed `create(key, request)`; `Control::with_creator` verifies the fixed binding |
| `AgentCloseRuntime` | Borrowed `caller()` / `current_agent_ref()`; `close_current(expected_rev)` returns a Send future with `Result<AgentSnapshot>`; `has_close_controller(canonical_ref)` and `request_close(canonical_ref)` reach original routes |

Create resolves current-Agent View and Sandbox per call, then uses the original
Store publication and task-bearing replay. The live View check deliberately
prevents a retained creator from creating a fresh task-less Agent after revocation.
An activation failure preserves durable publication. Legacy `create` retains
its request-ID semantics: a request ID alone does not make task-less creation
idempotent. `create_keyed` adds the canonical caller/origin/key namespace to both
forms through the original preparation and publication transactions.

Close requires its runtime's exact caller/current-Agent binding to match the
context. Current close waits for its original lifecycle owner; routed close may
return `Closing` after admission. Closing includes lifecycle retirement and
settlement; ordinary exact-Turn cancellation remains a separate operation.
The legacy creator/close adapters delegate to these same native operations.

Direct submission and exact-Turn observation/cancellation are also implemented:

```rust
impl Agents<'_> {
    pub fn send<R: InputRuntime + ?Sized>(
        &self,
        context: &CallContext<'_>,
        operation_key: &str,
        reference: &str,
        text: &str,
        expected_rev: Option<u64>,
        runtime: &R,
    ) -> Result<ActorQueueView>
    where
        R::Owner: AgentExecutionOwner;
}

impl Jobs<'_> {
    pub fn get(
        &self,
        context: &CallContext<'_>,
        canonical_turn_ref: &str,
    ) -> Result<Option<AgentTurnView>>;

    pub fn cancel<R: InputRuntime + ?Sized>(
        &self,
        context: &CallContext<'_>,
        operation_key: &str,
        canonical_turn_ref: &str,
        expected_rev: Option<u64>,
        runtime: &R,
    ) -> Result<AgentCancelReceipt>
    where
        R::Owner: AgentExecutionOwner;
}
```

`Service::jobs()` returns this borrowed facet. `AgentExecutionOwner: InputOwner`
adds `send(PreparedAgentSend)` and `cancel(PreparedAgentCancel)`; the prepared
values are opaque, non-serializable and tied to their original Store. The route
and concrete associated owner are shared with staged Inputs. Direct submission
preserves draft contents and `inputs_rev`.

For these two native operations, keys contain 1–64 ASCII letters/digits or
`._-:`. Their namespace is the authenticated stable caller and host-bound current
Agent Session/branch. Method, resolved canonical target, original text and optional
Agent revision are fingerprinted; changing any of them under the same key conflicts.
This rule spans send/cancel/create and destination Sessions. Text is 1–65536 UTF-8 bytes;
control characters other than newline/tab are refused. Cancellation requires a
fully canonical Agent ref followed by one positive canonical-decimal Turn suffix.

Current View authorizes factual replay; fresh mutations additionally require
Submit/Control, checked inside original queue/control acceptance with any revision
precondition. Replay needs no surviving live route. Send returns the original
queue projection; Pending has no Turn ID. Failed wake preserves acceptance.
Cancellation returns `{ request_id, turn_id, state }`; Applied is a control receipt,
while Prepared/Unknown/Inspected forbid automatic redelivery. The original owner
matches the exact Turn while holding its state lock.

An immutable origin locator is atomically recorded with original custody, without
another outcome state machine or schema migration. New locators are capped at
8192 per origin Session; existing replay remains available. Lookup reuses the
Session audit index and is a scan within that Session, not a constant-time key
index. Existing v2 methods retain these native result shapes. The public
`OperationReceipt<T>` read projection uses the original operation key and bound
origin as described in §5; it does not change the wire method or re-key a receipt.

### Implemented shared control and attached stdio subset

`aw-control` now owns the existing pure ExecutionRef parser and the opt-in
`wire` contracts. The former `aw_tools::execution_ref` import re-exports that
single implementation. Its default dependency set has no serde, Agent, Store,
runtime or transport; `wire` adds serde/serde_json, the existing portable kernel
for Budget validation, and SHA-256 for canonical metadata identity. `aw-host/service` and
`aw-client` consume the same checked request, response, reference and integer types.

| Method | Request | Result |
|---|---|---|
| `system.describe` | Empty object | Version, immutable origin Agent ref, supported methods and bounded limits |
| `agents.get` | Canonical `agent_ref` | Reduced Agent state, decimal revision/active Turn and effective permissions |
| `agents.list` | Canonical `project_ref`, optional `after`, bounded `limit` | Authorized Agent page and explicit continuation or null |
| `agents.create` | Required operation key; optional history source, Project, title, initial task, access and Sandbox selection | Published Agent view after original activation returns; advertised only with a bound trusted creator |
| `agents.close` | Canonical `agent_ref`, required decimal `expected_revision` | Current authorized Agent view in `closing` or `closed`; advertised only with a bound trusted lifecycle capability |
| `agents.edit` | Canonical `agent_ref`, required decimal `expected_revision`, title | Current authorized Agent view after the original CAS write |
| `agents.admission` | Canonical `agent_ref`, required decimal `expected_revision`, open/held state | Current authorized Agent view after the original CAS write |
| `agents.access.list` | Canonical `agent_ref` | Owner and grants, caller permissions, Agent and ACL revisions |
| `agents.access.set` | Canonical `agent_ref` and `principal_ref`, required decimal `expected_revision`, permissions or explicit null | Current authorized Agent view after the original CAS grant/revocation |
| `agents.send` | Canonical `agent_ref`, text, optional decimal `expected_revision` | Original queue request ID/state/revision and optional allocated Turn |
| `inputs.list` | Canonical `agent_ref` | Complete ordered metadata: Input-plan revision, up to 256 IDs and intents; no text bodies |
| `inputs.read` | Agent, Input ID, expected plan revision, byte offset and 4–16384-byte limit | UTF-8 text chunk, exact revision, total byte length and nullable next offset |
| `inputs.add` | Required key and plan revision; ordered text/intent additions with optional before/after placement | Original compact Applied mutation receipt |
| `inputs.edit` | Required key and plan revision; Input ID and nonempty edit | Original compact Applied mutation receipt |
| `inputs.delete` | Required key and plan revision; distinct Input IDs | Original compact Applied mutation receipt |
| `inputs.send` | Required key and plan revision; optional distinct IDs, otherwise all staged Inputs | Original compact Applied publication receipt |
| `harnesses.prepare` | Required operation key; bounded `definition` | Original compact receipt with opaque revision, canonical digest and origin scope; no resolution or activation |
| `harnesses.list` | Optional `scope_agent_ref` and exclusive digest `after`; bounded `limit` | Caller’s candidate revisions and digests at one Agent |
| `harnesses.get` | Exact opaque `revision` | Authorized immutable normalized definition, digest and original scope |
| `harnesses.fork` | Exact `revision`, optional `proposed_name` | Correlated revision and editable definition; no persistent draft |
| `harnesses.diff` | Exact `before` and `after` revisions | Correlated endpoints and bounded semantic difference |
| `harnesses.binding` | Canonical `agent_ref` | Echoed Agent and explicitly nullable exact binding; no resolution or readiness assertion |
| `harnesses.for_turn` | Exact canonical `execution_ref` | Echoed Turn and explicitly nullable binding recorded at admission |
| `harnesses.activate` | Canonical `agent_ref`, exact `revision`, `expected_binding`, `boundary`; semantic key in envelope | Original HarnessActivationReceipt; advertised only with a trusted bound activator; changed Hook selection requires the configured driver's trusted native preparation |
| `jobs.get` | Exact canonical `execution_ref` | Echoed exact Turn plus an explicit observation or null; independent run, attachment, provider and retained-result facts |
| `jobs.cancel` | Exact canonical `execution_ref`, optional decimal `expected_revision` | Original Control request ID, exact Turn and Control state |
| `operations.get` | Original `operation_key` inside params | Echoed key plus an explicitly present original operation or null |
| `observations.read` | Canonical Agent/Turn `target`, optional opaque `after` | Current snapshot with cursor, unchanged or stale |
| `observations.watch` | Same `target`, required `after`, bounded `wait_ms` | Same comparison after a bounded async wait |

`aw_host::Control<R>` owns a Service handle, immutable trusted caller/origin and
an Arc to the existing `InputRuntime`, and optional trusted creation/close
capabilities. `dispatch(Request) -> Response` delegates synchronous calls to
those native facets; `dispatch_async(Request).await` additionally supports
Agent close and bounded observation waits.
Neither creates an executor, scheduler or receipt owner.
The production durable non-web Host binds the port to its existing Agent Router.
The existing input reader dispatches it before the main provider wait completes,
then sends replies through the existing serialized output lane. Queued work
needs its original owner to drive it. The MCP CLI now explicitly owns a bound
root Queue driver (§9); headless v2 admission alone does not start one. Child
workers retain their original wake path. Neither a Pending result nor an
Applied cancel result means a Turn has completed.

The existing v1 hello advertises `capabilities.control_v2: true` only when this
port exists. Thereafter typed callers send raw JSONL v2 requests and receive raw
v2 responses, without a v1 response wrapper. The v1 methods remain available.
Both versions share the original 1024-request-ID connection budget; duplicate IDs
are rejected before effects. Malformed undecodable input uses the existing
uncorrelated invalid-frame event; the typed client closes that connection.

`aw_client::StdioClient<R, W>` takes caller-established trusted AsyncRead/AsyncWrite
pipes. It offers `attach`, `attach_to`, `description`, `describe`, Agent
`list/get/create/edit/admission/access_list/access_set`, `agents_close(request)`,
direct `send`, exact `cancel`, read-only `operation(&key)` / `job(&turn_ref)`, and
`observations_read(request)` / `observations_watch(request)`. Staged Input methods
are `inputs_list/read/add/edit/delete/send`. `aw_client::contracts`
re-exports the shared types. It performs no process spawn, host discovery,
automatic reconnect or mutation retry. One call is
in flight. Taking both pipes before awaiting ensures cancellation, timeout,
malformed replies or connection loss closes the transport. A validated application
error preserves the connection. `attach_to` checks the expected origin but does
not authenticate the same host/Store or stable caller; the embedding owns that.

Requests are closed `{v:2,id,operation_key?,method,params}` objects. Agent
create/direct send, Turn cancellation and staged Input writes require operation
keys. Reads and CAS-only state writes reject them; state writes
require an explicit expected revision. Unknown or duplicate fields are rejected
from original JSON bytes. Results use `{v:2,id,result:{method,value}}`; errors use
`{v:2,id,error:{code,message,effect_state}}`, never both. ID, method and target
correlation are checked where represented. Revisions and Turn IDs are canonical
decimal strings throughout. Capability names are extensible bounded strings,
while requests remain a closed implemented method enum.

JSONL bounds, including LF, are 192 KiB/request and 640 KiB/response; text is
65536 bytes and keys are 64 bytes. Native errors are reduced to stable categories
and bounded static messages. After entering a mutating native facade, errors
conservatively report `effect_state: unknown`; a local schema/transport refusal
before dispatch reports `not_started`. The adapter does not infer absence of
effects from a generic Conflict/Storage error.

This is an implemented subset, not complete SDK/MCP parity across the target
surface. The generic receipt, lookup by operation reference, remaining method
families and executable shared preparation resolution remain open. Configured
compatible activation through the original adopted Agent driver is implemented
in §6. The optional MCP
adapter now projects these same implemented methods; see §9. `timeout_ms` in the
future envelope below is deliberately rejected by this initial schema; the SDK
has a local response-wait timeout that neither cancels nor re-admits accepted
work. Existing same-UID Unix IPC v1 remains unchanged: its web runner does not yet
own this native queue route.

### Implemented Agent state and access control

The six native Agent state methods now share origin-aware Store entry points:
`host_agent_get/list/edit/admission/access_list/access_set`. Origin View and
read target authority run in one snapshot. For mutations, origin View, target
Manage, expected revision and original effects share the same Immediate
transaction. Existing title/ACL mutation helpers and admission source checks
serve both legacy Store APIs and host-bound calls.

The public contracts reuse `AgentView`, `AgentPermissions`, `AgentAdmission`,
`DecimalU64` and checked refs. `ProjectRef` validates `/d:…/i:…/p:…`;
`PrincipalRef` validates `/d:…/i:…`. Both reuse the original Handle grammar.
Principal kind comes from the original owner and is `user` or `group`.

`agents.list` requires an explicit Project on the wire and accepts 1–256 rows.
Its `AgentPage { project_ref, agents, next_after }` contains only visible Agents.
A full page returns the last Agent as its continuation; a later page may be empty.
Each request is a fresh authorized snapshot, not a retained multi-page snapshot.
Response validation checks the Project, row count, unique references and exact
continuation. The initial `after` is optional; response `next_after` is required
and uses explicit null when absent.

`agents.access.list` requires Manage, matching its original owner. The bounded
view contains `agent_ref`, `owner_ref`, up to 512 grant entries, current
`revision`, `acl_revision` and caller `permissions`. Each entry contains its
canonical `principal_ref`, `kind`, `permissions` and `grant_revision`.
Internal authorization generations and storage identities stay private.

State writes deliberately use compare-and-set semantics:

- `agents.edit`: nonblank title, at most 160 UTF-8 bytes, no control characters.
- `agents.admission`: `open` or `held`; the original source/execution guard
  still controls reopening. Holding future admission leaves an active Turn intact.
- `agents.access.set`: a complete permission value grants access; explicit
  `permissions: null` revokes. Omission is malformed.
- Every write requires a positive decimal `expected_revision`. The operation
  key is forbidden, rather than accepted without a corresponding owner receipt.
- The result is a current authorized `AgentView` read after commit. It can show
  a later concurrent change and does not claim an immutable applied receipt.
  Self-revocation can commit and then deny the result read.

A single CAS rename looks like:

```json
{
  "v": 2,
  "id": "rename-17",
  "method": "agents.edit",
  "params": {
    "agent_ref": "/d:local/i:alice/p:repo/a:root",
    "expected_revision": "17",
    "title": "Review workspace"
  }
}
```

A lost reply, disconnect or post-dispatch error may follow a committed state
change. Inspect the current authorized Agent state and deliberately choose any
new CAS action. These methods have no operation-key receipt to recover through
`operations.get`. The SDK never silently refreshes a revision or retries.
Shared `Method::is_mutating` remains true for state writes;
`requires_operation_key` is independently true for send/cancel/create.

### Implemented canonical Agent creation

`agents.create` and `StdioClient::create(key, request)` use the shared
`CreateAgentRequest`. The request contains only caller-selected semantics:

| Field | Contract |
|---|---|
| `from` | Optional canonical Agent or exact Turn history source; one string via `AgentHistorySource` |
| `project_ref` | Optional canonical Project; defaults to the source Project, then the bound origin Project |
| `title` | Optional nonblank title, at most 160 UTF-8 bytes, no control characters |
| `task` | Optional nonblank initial task, at most 65536 UTF-8 bytes, no NUL |
| `access` | Tagged `private` (default), `inherit` (Agent source required), or `custom` with at most 512 unique canonical principal grants |
| `sandbox` | Tagged `auto` (default), or `existing` with canonical `/d:…/i:…/p:…/s:…` reference |

Defaults and limits reuse the original constructor. Cross-Project creation still
requires an explicit destination Sandbox; physical materialization remains with
its original owner. Execution binding/site, credentials, provider selection and
runtime identity cannot be supplied by wire fields.

```json
{
  "v": 2,
  "id": "create-17",
  "operation_key": "review-child-17",
  "method": "agents.create",
  "params": {
    "title": "Review worker",
    "task": "Review the current change and explain the risks.",
    "access": { "mode": "private" },
    "sandbox": { "mode": "auto" }
  }
}
```

The trusted `AgentCreator` capability is optional. `Control::with_creator` rejects
a different caller or origin; `system.describe` advertises creation only after
binding it. The durable CLI attaches its existing `StdioAgentCreatePort`. Its
legacy and v2 paths share a factory that resolves current trusted provider
configuration for each call, then uses `HostAgentCreator` and the original
`HostAgentActivation`. Explicitly configured native hosts can retain their own
provider selection. There is no new executor, worker registry or scheduler.

`SessionStore::host_agent_create` reuses the original constructor and its semantic
fingerprint. Task-bearing creation records its immutable origin locator inside
the original Prepared transaction, before external task custody. Task-less
creation records the locator and keyed metadata inside the original
`agent.created` publication transaction. Shared locator capacity and identity
helpers serve send, cancel and create; no new schema or outcome ledger is added.
The explicit private custody kind prevents missing task preparation from being
misread as task-less publication.

A successful response returns `AgentView` after the original activator returns.
If activation fails after publication, the response can report unknown effects
while `operations.get` returns factual Applied publication. That receipt is not
an assertion of current worker readiness. An explicit same-key retry reuses the
published Agent and invokes the original activation path, which reuses an
already-live owner. Changed semantics or a key already used for send/cancel
conflicts. Prepared, Rejected and Unknown construction states are observable and
are not automatically replayed. The SDK never retries implicitly.

Creation lookup returns `CreateAgentReceipt { request_id, state, agent_ref }`.
The states are `prepared`, `applied`, `rejected` and `unknown`. `agent_ref` is
required and explicitly null before publication; Applied requires the published
canonical Agent ref. Current origin authority protects every lookup; published
results additionally require current target View. Candidate IDs, private custody
locations, semantic digests and provider data remain private.

### Implemented shared Agent close

`CloseAgentRequest { agent_ref: AgentRef, expected_revision: DecimalU64 }`
is a required positive-revision CAS request. `Call::AgentsClose` and
`ResultValue::AgentsClose(AgentView)` serve native Control, attached
`StdioClient::agents_close` and MCP `aw_agents_close`. Success must name the
requested Agent and report `closing` or `closed`; an open Agent is invalid.

`Control::with_closer(Arc<C>)` accepts the existing
`C: AgentCloseRuntime + Send + Sync + 'static` and checks its caller/origin
against the immutable Control binding. No additional public runtime trait is
needed. Native close remains generic; the optional heterogeneous Control
boundary boxes only the close future. Discovery omits close without this
capability. The durable non-web CLI binds its original `HostAgentClose`.

Scoped preflight checks current origin View and target Control/CAS before live
topology lookup. Routed admission repeats them in the original Immediate
transaction. Current-Agent admission remains in its original lifecycle owner,
where origin and target are the same Agent. Final disclosure rechecks current
origin and target access. Original close admission and terminal settlement
signal the existing observation wake channel.

Current close awaits cancellation and factual settlement of the original Turn
and finite work, retires pending input, and checks original live Hook custody
before terminal Store close. Residual deferred messages or unresolved/resolved
native reservations return Conflict while durable `closing` and the original live
route remain. Trusted `actor_owner::Service::hook_custody()` reports exact counts
through the original writer-fenced controller, including terminal Actors. It does
not use the Running/Waiting-only RPC gate or add a wire field/method.

The idle close check does not wait on the Service Turn notifier: Runtime Hook
cleanup does not signal that notifier. Original authenticated cleanup must dispose
of custody, then the caller explicitly retries with the current lifecycle revision.
Zero counts do not bypass poisoned/claiming Input, active Run, Jobs, CAS or Runtime
release checks and do not certify physical implementation retirement.

Routed close can return `closing` after its controller is signalled. Observe
`agents.get` or `observations.read/watch` for terminal state.

Close has no operation key or new receipt ledger. After an uncertain reply,
inspect current lifecycle/revision; an explicit further close uses that observed
revision. Neither SDK nor transport silently repeats it. MCP retains an entered
close in an owned async task under the existing dispatch permit, even if the
request waiter disappears. Normal connection shutdown drains that task.
Headless stdio uses its existing lazy reader runtime and completes dispatch
before reading the next request; other connections can observe progress.
An embedding that calls `dispatch_async` directly must retain an entered close
future through settlement. Runtime/process termination can still interrupt it.

Example shared request:

```json
{
  "v": 2,
  "id": "close-17",
  "method": "agents.close",
  "params": {
    "agent_ref": "/d:local/i:alice/p:repo/a:root",
    "expected_revision": "17"
  }
}
```

### Implemented staged Inputs

The shared family reuses the original staged plan, encrypted payloads, mutation
receipts, Queue and live authority controls. The existing native full-snapshot
APIs retain their behavior. The additive native facade exposes:

| Native `Service::inputs(&runtime)` | Result |
|---|---|
| `plan(context, agent)` | `AgentInputPlanView` |
| `read(context, agent, id, revision, offset, limit)` | `AgentInputText` |
| `add_keyed(context, key, agent, items, revision)` | `AgentInputMutationReceipt` |
| `edit_keyed(context, key, agent, id, edit, revision)` | Same original receipt |
| `delete_keyed(context, key, agent, ids, revision)` | Same original receipt |
| `send_keyed(context, key, agent, ids, revision)` | Same original receipt after publication |

**Inspection.** `InputPlanView { agent_ref, revision, items }` contains the full
bounded order of `InputSummary { id, intent }`, capped at 256 entries. Listing
does not open the vault or decrypt draft text. `InputIntent` is
`followup { after? }`, `steer { turn }` or `interrupt { turn }`; supplied
Turn numbers are positive decimal strings.

`inputs.read` requires the observed Input-plan revision. Its `offset` and
`limit` count UTF-8 bytes, not characters. Offset must fall on a character
boundary; the end rounds down to a complete character. Limits are 4–16384
bytes. The result includes `agent_ref`, `id`, `revision`, `offset`,
`total_bytes`, `text` and required nullable `next_offset`. EOF returns
empty text and null continuation. A changed plan revision conflicts, so callers
can restart deliberately instead of combining chunks from different revisions.

Current origin View, target View, plan revision, selected payload and digest
verification share one Store read transaction. Reads open only existing encrypted
custody; missing keys never initialize a replacement vault. Each original text
is at most 64 KiB. A metadata list, a text chunk and a mutation receipt all fit
the shared response model without serializing a potentially 16 MiB full plan.

**Mutation identity.** All four writes require `operation_key` and positive
`expected_revision`. This revision belongs to the Input plan, independently of
the Agent lifecycle/state revision. Keys share the existing stable caller,
bound origin and key namespace across creation, direct execution and Inputs.
Method, target and native semantic arguments are fingerprinted. Additions are
ordered; deletion and explicit Send selections use set semantics.

The existing host-operation locator is recorded in the same transaction as
original Input custody: Applied add/edit/delete, Prepared live control, or
Applied followup-only Send. It adds no outcome state machine. Original
`agent_input_mutation_replay` remains authoritative. Origin and current caller
binding are checked at preparation and original acceptance; target permission,
plan revision and source/writer checks retain their existing owners.

**Receipts.** `InputMutationReceipt` contains:

- Canonical `agent_ref`, original `request_id`, and
  `operation: add | edit | delete | send`.
- Factual `state: prepared | applied | rejected | unknown`.
- Required nullable `resulting_revision` and bounded original `input_ids`.
  Only Applied carries a resulting revision; other states carry null.

Direct mutation success requires Applied. `operations.get` exposes every
retained factual state using the corresponding `inputs.*` operation variant.
The original receipt is immutable after Applied and does not track later plan
changes. Add preserves minted ID order; edit selects one ID; delete and Send
retain original accepted order while replay selection comparison is set-based.

Same-key Applied replay occurs before live lookup or wake. Prepared, Unknown
and Rejected outcomes require inspection and never redeliver control. A
concurrent prepared Send that loses the original revision/selection race
conflicts. Successful Send means original Queue/control publication, not Turn
completion; a failed wake leaves accepted work in original custody.

Native and shared Send reuse one generic host publication/rollback path, retaining
the same resolved live owner through staging and withdrawal. Prepared handoffs
are tied to their Store and current stable caller. Uncertain withdrawal records
Unknown in the original receipt and remains recoverable through operation lookup.

Example keyed staging request:

```json
{
  "v": 2,
  "id": "stage-review",
  "operation_key": "review-input-1",
  "method": "inputs.add",
  "params": {
    "agent_ref": "/d:local/i:alice/p:repo/a:root",
    "expected_revision": "1",
    "items": [
      {
        "text": "Review the current changes.",
        "intent": { "kind": "followup" }
      }
    ]
  }
}
```

### Implemented original-operation lookup

`Service::operations().get(&context, operation_key)` returns
`Result<Option<HostOperationReceipt>>`. The cheap borrowed facet needs only its
original Store. Native `HostOperationReceipt` is a method enum:
`Send { agent_ref, receipt: ActorQueueView }`,
`Cancel { agent_ref, receipt: AgentCancelReceipt }`, or
`Create(AgentCreateReceipt)`. These are re-exported from `aw_host::service`.
Creation can therefore represent pre-publication custody without a fake target.

The original stable caller + origin Session/branch + key derives the same request
identity used by send/cancel/create. One read transaction checks current origin View,
finds the existing immutable locator, checks current target View, and reads the
latest original Queue/Control/construction fact. Creation checks target View
only after publication; origin authority protects its preparation receipt. No runtime resolution, wake, admission,
writer claim, new receipt ledger or storage migration is involved. Lookup shares
identity and receipt helpers with mutation replay, but reads Prepared/Unknown/
Inspected controls factually; mutation replay continues to reject those states.

The raw request is a read, with no outer mutation key:

```json
{
  "v": 2,
  "id": "lookup-17",
  "method": "operations.get",
  "params": { "operation_key": "review-17" }
}
```

Its typed `OperationLookup` result echoes the key and requires an explicit
`operation` member. A found operation is tagged by its original method:
`agents.send` contains `{agent_ref, receipt: InputSubmission}`;
`jobs.cancel` contains `{execution_ref, receipt: CancelReceipt}`;
`agents.create` contains its `CreateAgentReceipt`. Response key
correlation and cancellation target/Turn consistency are validated. Text,
fingerprints, internal Session/branch IDs and owner-process details are excluded.

`operation: null` means no locator existed in this authorized namespace at the
read snapshot. It neither waits for an in-flight request nor proves that an
uncertain request had no effects. An omitted member is malformed, never inferred
absence. A present locator with malformed, duplicate, mismatched or missing custody
returns an error. A lookup error's `effect_state: not_started` describes the read
request; it says nothing about the original mutation's effects.

`StdioClient::operation(&key)` performs this read without implicit replay.
It remains available when the original runtime route is gone. Queue Settled and
Control Applied retain their original meanings; they are not terminal Turn
outcomes. Exact Turn/result observation is implemented below; repeatable
snapshot cursors and bounded watching are specified in §8.
Lookup reuses the bounded original audit reads and Session index; it does not
introduce an O(1) operation index or automatic polling.

### Implemented exact Turn/result observation

Native `Service::jobs().get(&context, canonical_turn_ref)` returns
`Result<Option<AgentTurnView>>`. Attached `StdioClient::job(&TurnRef)` returns
`JobLookup` through the shared `jobs.get` method. Both require an exact canonical
Agent Turn; Agent roots, relative refs and finite Job/Node suffixes are refused.
The native view and enums are re-exported from `aw_host::service`.

One read transaction checks origin and target View, then the original context
source authorization before disclosing a retained run or answer. Revocation of
imported or derived source access still applies after later checkpoints. The
query uses the original run's exact Session/branch/Turn identity; retries have
separate Turn identities. A live route is unnecessary.

| Field | Meaning |
|---|---|
| `status` | Original run status: `running`, `completed`, `failed`, `cancelled`, `incomplete` or recovered `interrupted` |
| `attachment` | Original history attachment: `pending`, `attached`, `conflict` or legacy `unattached` |
| `provider_dispatch_unknown` | Whether the original attempt currently records unknown dispatch; false also includes known in-flight work and does not promise settlement or zero charge |
| `result` | Explicit null when no final result is retained; otherwise the bounded public final answer, even while attachment is pending or conflicted |
| `result.answer_truncated` | Whether the retained answer was truncated for this response; the returned prefix is at most 65536 UTF-8 bytes and ends on a character boundary |
| `result.needs_reconciliation` | The immutable final Turn's original tool-effect reconciliation flag; it does not track later reconciliation or replace provider uncertainty |

The read has no outer operation key:

```json
{
  "v": 2,
  "id": "turn-17",
  "method": "jobs.get",
  "params": { "execution_ref": "/d:local/i:alice/p:repo/a:root/t:17" }
}
```

A completed answer with a history attachment conflict is an ordinary factual
result, not permission to invoke the provider again:

```json
{
  "v": 2,
  "id": "turn-17",
  "result": {
    "method": "jobs.get",
    "value": {
      "execution_ref": "/d:local/i:alice/p:repo/a:root/t:17",
      "observation": {
        "status": "completed",
        "attachment": "conflict",
        "provider_dispatch_unknown": false,
        "result": {
          "answer": "The retained public answer.",
          "answer_truncated": false,
          "needs_reconciliation": false
        }
      }
    }
  }
}
```

The response must match the complete requested Turn ref, including its Agent.
Both `observation` and nested `result` must be present; explicit null is valid,
omission is malformed. A null observation means no exact run exists in this
read snapshot of a visible target. It does not await acceptance or prove no
prior effects. A read error's `not_started` state concerns only this read.

Only the public answer and original reconciliation fact are selected from the
final node; prompts, private model context, provider errors, tool receipts and
internal run IDs are excluded. The original answer is not modified by truncation.
A known final-node reference with missing, malformed or mismatched data errors
rather than turning into an empty answer. This bounded snapshot introduces no
runtime, polling, retry, attachment or recovery action. Event cursors and finite
Job observation remain separate foundation work.

See [FOUNDATIONS](FOUNDATIONS.md#initial-implementation--agent-state) for scope.
The remaining contracts in this document are targets unless explicitly identified
as implemented above.

### Foundation delivery contract

The foundation establishes every public family already named in this plan,
including the boundaries needed by later optional implementations. A list of
future method names alone does not satisfy this requirement.

| Contract family | Established during HP-1–3 | Later component work |
|---|---|---|
| Public operations | Typed request/result definitions and bounded schemas for every §7 method; native/wire projection; read/mutation identity; original owner mapping | HP-4 broadens client conveniences and transport/profile coverage; each component supplies its own implementation |
| Invocation and effects | Host-minted CallContext, role scope, original operation/cancellation identity, deadline/budget narrowing, receipts and typed errors | Components consume the same admission/cancellation owners |
| Composition | HarnessDefinition, exact component references, typed registration handles, preparation, dependency/state compatibility, binding CAS and retirement | HP-5 adds context/strategy algorithms; HP-6 adds dynamic implementations |
| Observation and events | Owner-local query/page/cursor types, bounded read/watch, typed Event contracts, disclosure and current authorization | HP-7 adds experiment projections; new views reuse the same observation contract |
| Experiments and evaluation | ExperimentSpec/Start/Report, CaseSetRef, EvaluationContract, TrialRef/Measurement and evaluator invocation/result contracts | HP-7 implements trial dispatch, scoring and reporting through existing execution owners |
| Improvement and policy | ImprovementSpec, PromotionPolicy and the activation eligibility input/result contract; no separate promotion operation | HP-8 implements the controller and policy module; it depends on HP-7 reports |
| Inference and environments | Configured Provider/source identities, InferenceTargetRef/ResolvedInferenceTarget, capability/continuation/usage shapes and qualified resource-operation schemas | HP-9 adds richer adapters; qualified environment implementations evolve in their existing lane |
| Transport and extension wire | Control v2 framing/compatibility, MCP method/result mapping, ABI-3 manifest/callback/ctx schemas and version/refusal rules | HP-4 adds optional transports/profiles/Tasks; HP-6 implements expanded process callbacks and TS/JS authoring |

HP-1 supplies the shared public operation types and cross-cutting semantics.
HP-2 supplies the typed contributor/data contracts and composition relationships.
HP-3 completes runtime composition and exercises the baseline through native
Rust, attached Rust and a minimal real MCP adapter. Its implemented common path
includes discovery, create/send/observe/cancel and harness prepare/inspect/activate.

All declared optional request/result and component contracts must type-check
and produce their boundary schemas where encoding is required. The foundation
also compiles an external consumer against public crates, demonstrating a native
contributor without private root-application imports. Existing definition owners
and public role contracts are reused rather than wrapped in a universal plugin
object. Future algorithms, evaluator engines and every optional transport do not
need to be implemented to establish those boundaries.

A declared schema is not a runtime capability. Missing optional implementations
are absent from supported capabilities and receive a shared `unsupported` result
before new effects. Do not create empty managers, fake successful handlers or
parallel placeholder registries. Original receipt lookup remains available:
capability withdrawal never erases an earlier outcome or permits re-execution.
Known configured behavior whose required dependency is temporarily missing uses
`unavailable`, preserving its exact identity.

The [learning phase contracts](LEARNING_AND_DELIVERY.md) spell out experiment,
measurement, policy and inference fields; those data contracts are delivered
during the foundation, not discovered when those engines are implemented.
[FOUNDATIONS](FOUNDATIONS.md) owns the integrated foundation exit criteria.

## 2. Native contract and authority

Shared identity and control-v2 value types now live in dependency-light
`aw-control`. Its optional `wire` feature provides bounded DTOs and strict
serde validation. It owns no Agent, Store, transport or scheduler. The following
broader native contract remains a target; existing native facets are documented above.

```rust
// Proposed API shape; not compilable against the current repository.
pub struct Service { /* handles to existing host/Store/runtime owners */ }

pub struct CallContext {
    // Private: authenticated principal, owner scope, admission authority,
    // execution binding, original invocation namespace, disclosure context.
}
// No Deserialize or public constructor from arbitrary caller fields.

pub struct RequestMeta {
    pub operation_key: Option<OperationKey>,
    pub deadline: Option<Deadline>, // requested ceiling; host may narrow
}

impl Service {
    pub fn system(&self) -> System<'_>;
    pub fn agents(&self) -> Agents<'_>;
    pub fn inputs<'a, R: InputRuntime + ?Sized>(&'a self, runtime: &'a R) -> Inputs<'a, R>;
    pub fn jobs(&self) -> Jobs<'_>;
    pub fn harnesses(&self) -> Harnesses<'_>;
    pub fn extensions(&self) -> Extensions<'_>;
    pub fn observations(&self) -> Observations<'_>;
    pub fn events(&self) -> Events<'_>;
    pub fn context(&self) -> Context<'_>;
    pub fn sandboxes(&self) -> Sandboxes<'_>;
    pub fn checkpoints(&self) -> Checkpoints<'_>;
    pub fn experiments(&self) -> Experiments<'_>;
    pub fn operations(&self) -> Operations<'_>;
    pub fn inference(&self) -> Inference<'_>;
}
```

CallContext is the authenticated service context. The existing
aw_policy::OperationContext remains the pure policy-query descriptor; neither
its public fields nor deserialization confer authority.

Native operations take a borrowed CallContext separately from their request.
Authenticated adapters mint it from their actual connection/owner binding.
An external client cannot select its actor, writer epoch, source grant, payer,
execution site or credential custody by adding fields to a request.

A request can select an authorized resource or configured account where the
existing operation supports that choice. Selection is independently resolved
and checked; it is never an authority assertion.

Service construction starts no listener, package installation, model call,
extension process or scheduler. Optional capabilities become available only
after their existing owners are explicitly configured. Facets are cheap borrowed
views of that service; each name does not require an allocated manager, object-safe
trait or mandatory implementation dependency. Optional domain contract modules
must remain usable by clients without pulling their execution engines into them.

### Bound SDK facade and waiting helpers

The public embedding entry point is `aw_host::Service`, re-exporting
`aw_host::service::Service`. The crate root also re-exports shared AgentSpec,
HarnessDefinition, ActivationRequest and ExperimentSpec values. Attached callers
use `aw_client::Client` and the same pure request types re-exported by aw-client;
they never need aw-host or the CLI root library just to build a request.
Re-exports do not enable CLI, UI, HTTP/MCP server or durable-storage features.
Native PreparedHarness custody remains on the host side of the contract.

The mature product facade binds the host-authenticated caller once, while every
operation still revalidates current authority. It is an ergonomic projection of
the typed Service contract, not a second API owner or wire protocol.

```rust
let service = Service::embedded(config).await?;
let aw = service.client();
let agent = aw.agents().create(AgentSpec::new("researcher")).await?;
let result = agent.run("Map the architecture of this repository").await?;
service.shutdown().await?;
```

An attached program substitutes `Client::connect(endpoint).await?` for the
embedded construction and uses the same facet semantics. The native client calls
typed Service operations directly; it does not encode JSON or start a listener.
The attached `aw-client` remains independent of aw-host, Agent and Store code.
Share small typed request/observation helpers where useful; matching ergonomics
does not require a universal backend trait or another dependency-heavy SDK.

| Facade operation | Exact lowering and result |
|---|---|
| Service::embedded(config) | Construct the configured original host/runtime/resource owners in-process; no listener, package discovery, implicit inference or second scheduler |
| Service::client() | Borrow a client bound to the trusted principal/scope selected by host configuration; mint fresh CallContext for calls, not caller-supplied grants |
| Client::connect(endpoint) | Attach to an explicitly configured owner and authenticate through its transport; no local Store ownership |
| agents().create(AgentSpec) | Submit one agents.create mutation and observe its original construction receipt; return a bound Agent handle after factual creation, retaining that receipt/key |
| AgentSpec::new(name) | Use already-authorized configured harness/environment defaults; resolve their exact identities under the original creation intent before effects |
| AgentSpec::harness(revision) | Pure local request construction selecting that exact revision; no installation, grant or activation mutation |
| agent.run(input) | Submit one agents.send with one retained operation key; observe original Input admission and resulting execution until settlement; return its authorized result/receipts |
| agent.harness() | Authorized harnesses.binding read; revision() is the desired binding and binding_revision() is its CAS revision |
| harnesses().prepare(definition) | Submit the sole prepare mutation; return a Candidate retaining the original receipt and summary, with optional native PreparedHarness custody |
| experiments().compare(spec) | Submit one experiments.compare; return ExperimentRun retaining original operation/experiment/execution references as available |
| ExperimentRun::wait() | Observe that original execution and read its sealed report after factual completion; no additional trial admission |
| harnesses().activate(request) | One canonical activation mutation and its existing receipt; no automatic compare, rebase or policy bypass |
| Service::shutdown() | Stop new admission and shut down/drain owned runtime work through original cancellation/settlement owners; report unresolved work honestly and release owned resources through normal lifecycle |

`AgentSpec::new` does not reinterpret defaults on a retry. An explicit harness
overrides only selection within current authority. A created Agent may still
report unavailable dependencies through normal readiness; creation never performs
its first run implicitly. Shutdown does not delete durable Agent resources or
claim remote effects/billing stopped merely because the local host exited.
Dropping an attached client detaches observation and does not shut down the host.

Existing Service/wire APIs retain their domain-specific results. The attached
SDK can project `operations.get` as `OperationReceipt<OperationView>` without a
mutation. The proposed richer SDK Agent/Candidate/ExperimentRun values retain the original receipt and key;
they are client references, not additional execution or authority objects.
Candidate.revision() exposes the exact durable revision, and readiness remains
inspectable even when its optional native implementation closure is absent.

A mutation helper creates one semantic key before its first send and retains it
through waiting and transport retries. Pending helpers allow the caller to
capture that key before awaiting when recovery must outlive the client task.
Errors preserve the key, available original refs and uncertainty. Retrying an
uncertain helper never generates a replacement key automatically; recovery uses
operations.get or the original run handle. Dropping a wait detaches that wait;
explicit cancellation still targets the original owner. No client-side durable
execution ledger is introduced.

`agent.run` waits using bounded original-owner observation rather than repeatedly
submitting input. It does not assume an immediate execution_ref or infer that a
Job snapshot is terminal. The returned result is the authorized completed output
projection and references to retained output; it need not inline unbounded text.

`ExperimentRun::wait` returns a sealed report only after the original experiment
reaches factual completion. Cancelled, unresolved or incomplete execution returns
a typed outcome/error retaining the experiment and any report reference, rather
than presenting a partial snapshot as completed. A completed report can still
contain failed/refused trials, incomplete usage or an unfavorable conclusion;
coverage and promotion policy retain their normal meaning.

All builder methods below construct typed values locally:

```rust
let definition = HarnessDefinition::new("reviewer")
    .context(repo_context)
    .strategy(plan_work_review)
    .route(model_route)
    .toolset(workspace_tools);

let candidate = aw.harnesses().prepare(definition).await?;
let agent = aw.agents().create(
    AgentSpec::new("reviewer").harness(candidate.revision())
).await?;
```

The context/strategy/route/toolset arguments are registered typed references.
HarnessDefinition::new starts a local definition; the shown builders supply its
required component slots. Optional settings use schema-defined local defaults.
Preparation resolves selections to exact references under the original candidate
intent. Builders do not discover host configuration, register code or run effects.
`ActivationRequest::next_turn(agent, revision, expected_binding)` constructs the
canonical request; `.evidence(report_ref)` supplies its optional evidence field.
These are convenience constructors, not new wire operations.

```rust
let current = agent.harness().await?;
let mut draft = aw.harnesses().fork(current.revision()).await?;
draft.context = focused_context;
let candidate = aw.harnesses().prepare(draft).await?;

let report = aw.experiments().compare(ExperimentSpec {
    baseline: current.revision().clone(),
    candidate: candidate.revision().clone(),
    ..comparison
}).await?.wait().await?;

aw.harnesses().activate(
    ActivationRequest::next_turn(
        agent.id(), candidate.revision(), current.binding_revision()
    ).evidence(report.id())
).await?;
```

`comparison` is an explicitly configured ExperimentSpec with authorized cases,
evaluator, effect/environment policy, initial state, bounded parallelism and
budget. The struct update changes only its two harness references. Each displayed
mutation has its own original semantic key; the helpers do not hide a chain of
additional mutations. Competing activation remains conflict; report quality and
current policy decide eligibility.

### Typed contributor and host-port boundaries

HP-2 establishes the public authoring boundaries below using the existing R6
role contracts. Each registration retains its actual Rust input/output types.
Pure native registrations need no serde bound or wire schema; a codec and explicit
schema version are required only for an encoded/storage/model boundary.

| Contribution | Foundation contract | Existing runtime boundary |
|---|---|---|
| Context and instructions | ContextProgramRef and typed ContextProjection; ordered authorized inputs, provenance, truncation and bounded output | Original ContextFlow/summary acceptance; prompt hooks retain their narrower edit contract |
| Strategy and routing | StrategyRef for original loop/pipeline/registered controller; exact route references; typed work requests and receipts | Original Agent/TurnMachine, pipeline and Provider selection; no new inner loop |
| Tools, Hooks and Actions | Existing Tool/Hook contracts, typed Action input/output and local handles; role-specific invocation context | Exact ToolBindingAuthority, allowed Hook stage/Next/Defer, original effect admission |
| Resources and Views | Typed inert content; View resource/query/output types and bounded failure | Existing resource authorization and disclosure; views stay read-only |
| Events and handlers | EventKey<T>, schema/provenance, typed handler input and existing acknowledgment/cursor semantics | Original Store Event log, subscription and Input delivery |
| State and settings | StateKey<T>, StateSnapshot<T>/expected sequence and SettingKey<T>; explicit schema/semantic scope | Existing state/configuration owners; secret settings retain Vault custody |
| Semantic UI | Existing typed presentation/action bindings and role-scoped interaction results | Surface host and Action owner; no renderer or product view owns Agent execution |
| Evaluation | Exact evaluator reference, authorized case/output inputs, bounded score/measurement result and coverage | Ordinary admitted Agent/Job/pipeline work; scoring has no activation grant |
| Inference and native drivers | Existing Provider/SourceDriver/SandboxDriver/VaultProvider contracts plus typed optional capability/target facts | Their original executor/maintenance owners and native-only limits |

Native ExtensionContext may expose role-scoped Agent/input operations as well as
tools, state, events, settings, models, process and UI, with original cancellation,
deadline and causal budget. These ports call existing typed operations and never
grant mutable registry access. A View receives the narrower read context.
The initial Process Extension ABI exposes only ctx.tools/state/events/settings/
models/process/ui under its host-minted invocation scope; it does not inherit
every native port. Agent/input submission remains the canonical Service/Input
operation. Direct dynamic ctx.agent/ctx.inputs would require an explicit supported,
versioned schema and authority contract, not implicit inclusion from native context.

Use the R6 typed registration pattern: register a concrete role, receive a
typed handle, resolve/invoke that handle through its owner. Metadata descriptors
support discovery; native callers do not downcast them or serialize through
`serde_json::Value` to reach their implementation. Heterogeneous storage may
use private erasure at the actual runtime dispatch boundary.

The shared registration lifecycle covers stage/validate/publish, retained exact
use, withdrawal and retirement. A component's state schema, role, authority
requirements and compatibility declare how that lifecycle applies; no new
generic lifecycle engine replaces its existing owner. Registration identity,
component schema, implementation revision and root snapshot generation remain
distinct. Root publication gives one coherent composition and does not stale
unrelated typed handles.

The foundation makes these seams usable and compile-checked. Concrete algorithms
and additional dynamic role adapters can then evolve without changing the service
context, receipt semantics, registry ownership or transport envelope.

### Implemented atomic native extension registration

`aw_agent_core::ExtensionRegistry` publishes Events, EventHandlers, Views, Hooks,
Context, LoopStrategy, State, SourceDriver, SandboxDriver and VaultProvider under
one typed root. Standalone leaf constructors create private roots; there is no
second copy of definition state.

```rust
let registry = aw_agent_core::ExtensionRegistry::new();
let (event, handler, view) = registry.register("example", Some(0), |registration| {
    let event = registration.event_type::<Ready>("ready", 1)?;
    let handler = registration.event_handler("index", &event_pattern, 1, Indexer::new())?;
    let view = registration.wire_view("summary", 1, SummaryView)?;
    Ok((event, handler, view))
})?;
```

`event_pattern` is the original canonical Event pattern chosen by the handler's
host; registration does not authorize subscriptions to it. The closure receives
an extension-scoped registration builder; its result is returned only after complete validation and one successful publication. A
failed closure, rejected contribution (even when caught by the callback), or stale
expected root revision publishes no staged member. Empty registrations are rejected.
The builder's `event_type`, `event_handler`, `hook`, `view` and `wire_view` methods reuse
the same typed insertion and validation as their public leaf APIs. Native
implementations stay native; wire codecs are opt-in where already supported.

Root `revision()` is the aggregate CAS version. Each leaf's `revision()` and
expected-revision argument remain local; each typed handle keeps its own
registration identity. An unrelated publication does not stale that handle.
Private per-registration identity also prevents a tentative handle retained
from an abandoned transaction from matching a later equal-looking registration.

`registry.snapshot()` captures one owned immutable generation for coherent
cross-leaf lookup. Its typed `event_type`, `event_handler`, `hook` and `view` accessors
return the original descriptor or concrete native handle. Separate ordinary
leaf reads can observe different successive generations; callers requiring one
composition use the root snapshot. An owned snapshot retains its exact definitions
even after live registry owners are dropped; it is not a readiness check.
A snapshot or native handle is not authority
to invoke effects, publish Events, read a resource or activate a durable handler.

Root publication is additive. Withdrawal stays with each leaf's original owner
and requires its quiescence checks, including live implementations and root
facades/snapshots where applicable. No MCP request installs native code;
publication does not change an Agent's harness binding.

Checked native preparation resolves declared SourceDriver, SandboxDriver and
VaultProvider dependencies against their exact typed registrations. The owner
supplies a stable implementation revision and interface version at insertion or
replacement; neither derives from artifact schemas, projection modes or local CAS.
Bare registrations remain usable directly, not as checked dependencies.
`from_resolved` retains the exact implementation without pinning the whole snapshot.
These are fixed native dependencies, not swappable Agent roots. Source compatibility,
Sandbox execution and credential authority remain with their original owners.
See [Rust SDK](../../docs/SDK.md#native-driver-registration).

### Implemented exact native Hook revisions

Hooks reuse `aw_agent_core::Extension` and its existing `on_hook` contract.
`HookRegistry` owns definitions; the original Agent owns the selected ordered
hook chain, stage dispatch, timeout, cancellation, continuations and validation.
Registration and lookup never call a Hook method, including `Extension::name`.

```rust
let key = registry.register("example", None, |registration| {
    registration.hook("instructions", "instructions-v1", 1, NativeInstructions)
})?;
let native = registry.snapshot()?.hook(&key)?;
let agent = aw_agent_core::Agent::builder(provider, options)
    .shared_extension(native)
    .build()?;
```

`HookKey<H>` retains exact native registration identity and type. Its descriptor
contains `extension`, `id`, `implementation_revision`, `schema_version` and local
`registration_revision`. The stable implementation token is supplied once by the
trusted publisher: 1–256 ASCII alphanumeric or `._-:` bytes. Publication counters
retain only their existing local/CAS meanings. A second registration under the
same namespace, local ID and implementation revision is rejected; different
immutable revisions coexist and require explicit selection. There is no latest
alias or in-place code replacement.

The leaf supports `register`, `register_if`, `reader`, `get`, `descriptor`, `list`,
`revision` and `remove`; a registered reader provides typed `get`, `descriptor`,
`list` and local `revision`. `register_if` fences the leaf revision, while the
root registration callback fences the complete snapshot. Withdrawal requires
exclusive root custody and no retained readers, snapshots or native Arc/Weak
users; it cannot remove an installed Agent's hook or invalidate a continuation.

`SnapshotResolver::hook` also checks the registered implementation revision
against `ComponentRef.revision`. Native registration remains the publisher's
assertion of what that token implements. The host explicitly supplies the
resolved Arc through `AgentBuilder::shared_extension` or the existing trusted
registration method before native harness adoption/restoration. Registry order
and the normalized component set do not determine dispatch order. The original
Agent preserves the host's explicit order and validates names and chain limits.

A registered Prompt hook can prepend bounded trusted instruction contributions;
it cannot rewrite accepted messages, user input, attributed context or private
provider state. Source imports and paid compaction keep their original
ContextFlow/journal owners. The same existing dispatcher applies at its existing
Agent and auxiliary seams; registration creates no new execution seam.
Publishing R2 alone leaves an Agent's installed R1 unchanged. Explicit native
selection and replacement are described below; the shared installed-only path
still rejects a changed executable hook graph or order.

### Implemented ordered native Hook selection and driver resolution

The November 29 continuation completes the preserved slice's feature cleanup,
adapter/Store, dependency and strict checks. The original native scenario still
covers empty-suffix rollback/replay/restart; current results are in [TODO](TODO.md).

Schema 2 gives the portable definition an explicit `hooks` array of exact declared
Hook references. That sequence, rather than registry or component-set order,
identifies the selected native chain. `FrozenComponents::from_snapshot` resolves
native Hook keys against the original coherent snapshot, registered code revision,
namespace, schema and exact registration identity. Preparation projects the
ordered sequence from those checked native handles. A metadata-only bundle cannot
make a nonempty selection executable; an explicit empty selection is valid.

The core exposes the existing installation guard through:

```rust
prepare_frozen_harness_with_hooks(
    pin, system_prompt, limits, hooks: Vec<Arc<dyn Extension>>,
    custody: Arc<dyn Send + Sync>,
)
prepare_frozen_harness_replacement_with_hooks(
    expected, next, system_prompt, limits, hooks: Vec<Arc<dyn Extension>>,
    hook_custody: Arc<dyn Send + Sync>,
)
```

The original Agent dispatches its fixed host prefix followed by the selected
suffix for journaled Turns. Its original chain validator bounds the combined
prefix and suffix to 32. Routing, planning, review and Summary capture that exact
chain with its original Agent scope under their separate admission contracts below.
Other auxiliary execution and factory paths retain their fixed hooks.
Registration and preparation execute no Hook callback. Initial provider/tool and
native custody stay retained; current selected custody changes with successful
installation. Existing Arc/Weak ownership governs release, without an immediate
retirement promise or a new lifetime manager.

Explicitly prepared native activation may replace selected Hook bindings while
preserving all nonselected bindings and their complete dependencies, the four
roots, original authority and Store CAS/replay. Settings remain unsupported.
Schema 1 may upgrade to schema 2 through native preparation; schema 2 cannot revert
to schema 1. `activate_installed` requires unchanged schema, ordered selection and
graph. The host may configure the original adopted driver with the native-only
`HarnessResolver` capability:

```rust
pub trait HarnessResolver: Send + Sync {
    fn resolve(&self, candidate: &HarnessRevision) -> Result<NativeHarnessPreparation>;
}
```

Ordinary trusted closures implement this trait. `NativeHarnessPreparation` is an
opaque retained value constructed from checked `PreparedHarness<T>` when the
`harness` feature is enabled. It retains the exact normalized definition, digest,
ordered checked Hook handles and original snapshot/native custody. It has no wire
representation, raw native constructor, downcast or resolver registry. The service
exposes `activate_prepared` alongside the existing direct typed `activate_native`;
both use the same compatibility, current-authority, CAS and installation path.
The `service` feature alone does not acquire the preparation dependency.

The driver first checks original replay/authority/busy state, then resolves changed
composition outside its Queue admission mutex. It rechecks replay, binding and
availability under that fence, and the native service repeats authoritative final
checks before committing. Unchanged schema/order/graph bypasses resolution and
retains installed handles. Self-MCP on an active Turn refuses before enqueue.
Configured shared Control, attached Rust and MCP use their existing activation
request/receipt; callers never provide code or implementation identity as a grant.
Missing exact native resources return `Unavailable`; entered activation preserves
its existing conservative effect state rather than claiming no effect started.

Resolution must be trusted and effect-free: no process/model execution, new grant
or waiting for work on the same Agent. Native code is not a hard wall-clock bound.
The core's opaque `retain_harness_hook_custody` guard lets the driver retain actual
Hook Arcs and native bundles across the cold installation fence, then release them
outside its mutex; rejected/processed candidates follow the same lifetime rule.
Ordinary Turns perform no new chain clone or retention allocation. Overlapping
older closures, other auxiliary admission and full retirement remain separate work.
SQLite remains schema 66; configuration and Sandbox boundaries do not change.

## 3. Capabilities and versions

CapabilitySet describes supported operations, bounded modes and schema versions.
It is not a permission token. Discovery must filter protected object metadata;
a supported method may still refuse a particular caller, resource or effect.

Proposed discovery response:

```json
{
  "api_version": 2,
  "capabilities": {
    "harnesses": ["read", "prepare", "activate.next_turn"],
    "agents": ["read", "create", "send", "close"],
    "observations": ["read", "watch"],
    "experiments": [],
    "durability": "sqlite"
  },
  "limits": {
    "request_bytes": 196608,
    "request_timeout_ms": 30000,
    "page_items": 200,
    "watch_wait_ms": 30000
  }
}
```

These are proposed v2 ceilings, not copied claims about current transport limits.
The host may advertise lower effective bounds. Actual operation schemas impose
additional collection, text, recursion, result and resource limits.

Initial v2 control request ceiling: 192 KiB; response frame ceiling: 640 KiB;
observation event ceiling: 64 KiB; page count: at most 200; bounded watch wait:
at most 30 seconds. Large results use existing authorized retained-output or
artifact references, never an unbounded inline result.

Current limits remain distinct:

| Existing protocol | Verified limits |
|---|---|
| aw.rpc v1 | 192 KiB request; 64 KiB event; 640 KiB frame; request IDs up to 64 bytes |
| aw-client IPC v1 | 1 MiB request; 32 MiB response; 128 KiB prompt |
| Process Extension ABI 2 | 256 KiB frame; 128 KiB manifest; 8 processes; 32 tools; 3 hook names |

V2 must not silently reinterpret v1 numeric or method formats. New unbounded
counter/revision values use decimal strings on the wire to preserve precision
in JavaScript; native types remain checked integers. Legacy adapters retain
their old encodings and reject values they cannot represent safely.

Requests remain closed: unknown fields are rejected, including new authority
fields. Clients may ignore additive response metadata, but must refuse unknown
required capabilities, behavior discriminators or semantics before acting.
A new behavior requires an explicit supported capability/version; it cannot be
smuggled through an ignored field. Optional metadata never changes authority.

Component evolution is local. Each encoded component contract has its own schema
version and compatibility rule, and executable registrations retain their own
identity/revision. Adding a compatible implementation or optional capability must
not advance one global revision clock or require coordinated upgrades of unrelated
components. A real shared-contract change uses an explicit compatible addition
or version transition; it is never hidden as a private implementation change.
Native Rust updates may require rebuilding their consumers. The contract does not
promise an eternal Rust source ABI or hot-loadable native binary ABI.

## 4. AW control envelope

The target aw.rpc v2 envelope extends the implemented bounded JSONL subset
above. Activation is implemented as specified in §6; the deadline, preparation
and promotion-evidence extensions remain targets. It is not
JSON-RPC or the Process Extension wire. IPC v2 can reuse its domain request/result types
while retaining authenticated framing appropriate to the socket.

```json
{
  "v": 2,
  "id": "request-17",
  "method": "harnesses.activate",
  "operation_key": "activate-repo-helper-9",
  "timeout_ms": 10000,
  "params": {
    "agent_ref": "/d:personal/i:alice/p:repo/a:helper",
    "revision": "hr:repo-helper:9",
    "expected_binding": "12",
    "boundary": "next_turn",
    "evidence_ref": "experiment:comparison-4"
  }
}
```

- id correlates a response on this transport; maximum 64 ASCII characters.
- operation_key is the stable semantic mutation key; maximum 64 characters.
- Method and parameter schemas are closed and reject unknown fields.
- The host authenticates the operation namespace; it is not caller-selected.
- Plain references are bounded identifiers, not bearer capabilities.
- User-supplied deadlines only narrow an existing authorized budget.
- No fields for raw Process IDs, ActorKey, grants or authority epochs.
- A duplicate in-flight transport ID is a protocol error, not a new operation.
- Absent operation_key is allowed only for documented reads or explicitly
  non-replayable operations whose error semantics require fresh user intent.

Optional timeout_ms is an integer from 1 to the advertised request ceiling
(initially 30000). It bounds this request's wait and admission attempt, not the
lifetime of accepted queued work or an already admitted execution. The adapter
maps it to a monotonic RequestMeta.deadline, narrowed by the original caller's
remaining deadline; nested calls cannot restart that budget. If it expires
before acceptance, no new work is admitted. After acceptance, expiry only ends
the response wait: inspect original custody and use an explicit cancellation
operation if cancellation is intended. A timeout racing acceptance is uncertain.
Retries may change their response-wait ceiling but never extend an original
execution deadline, reset a budget or repeat an accepted mutation. Execution
limits remain explicit semantic operation parameters owned by that executor.

Mutation fingerprints cover the canonical method, resolved target and semantic
arguments, including expected revision and exact component references. They
exclude transport ID, connection, timeout_ms and presentation options. Resolution must not
turn a retry into a request against newly changed defaults.

The semantic namespace comes from the authenticated original caller and owner.
Transport reconnects cannot mint a new namespace for the same durable intent.
Same key and same fingerprint returns original custody; changed fingerprint
conflicts. A timeout never authorizes an automatic new key.

Existing aw.rpc v1 constructors that use their RPC ID as the original identity
keep that mapping exactly. The v2 adapter adds operation_key explicitly; it must
not re-key old Prepared/Applied/Unknown records during migration.

## 5. Receipts, errors and uncertainty

OperationReceipt is a projection of an original operation owner, not a new
universal journal. The implementation reuses the relevant Store/input/Job/
constructor receipt or introduces the minimal missing record in that owner.

```rust
pub struct OperationReceipt<T> {
    pub operation_ref: OperationRef,
    pub disposition: Disposition,
    pub execution_ref: Option<ResolvedExecutionRef>,
    pub value: Option<T>,
    pub observation: Option<ObservationCursor>,
}

pub enum Disposition {
    NotStarted, Accepted, Running, Applied, Failed, Cancelled, Unknown, Compacted,
}
```

`OperationRef` is `{ origin_agent_ref, operation_key }` in the same authenticated
host and caller namespace, not an independently issued ID or grant. Use
`StdioClient::operation_receipt(&reference)` on the bound connection: it checks
the origin before the existing `operations.get` read, returns `None` if no
receipt was observed and otherwise preserves the complete domain value. A
settled Queue submission can identify its allocated Turn; a cancellation target
alone cannot. No general compaction tombstone is synthesized.

Dispositions describe the original operation. Accepted means its original owner
accepted or queued the work; it does not imply an admitted Turn or successful
effect. The domain payload explains the actual owner state. Applied is a
committed factual operation result. Failed or Cancelled does not
prove that no external effect occurred. Unknown retains custody and blocks
automatic repetition. Compacted keeps the non-retryable identity even when its
payload is no longer available.

```json
{
  "v": 2,
  "id": "request-17",
  "result": {
    "method": "harnesses.activate",
    "value": {
      "operation_ref": { "origin_agent_ref": "/d:personal/i:alice/p:repo/a:main", "operation_key": "activate:71" },
      "disposition": "applied",
      "value": {
        "binding": {
          "agent_ref": "/d:personal/i:alice/p:repo/a:helper",
          "desired_revision": "hr:repo-helper:9",
          "binding_revision": "13"
        },
        "readiness": "prepared"
      }
    }
  }
}
```

The example illustrates a **target** receipt, not the current `harnesses.activate`
response (which returns the original `HarnessActivationReceipt`). For the 12
keyed, data-only catalog declarations the success schema wraps the domain value
in `OperationReceipt<T>`. The result envelope carries its method discriminator;
for a wrapped method its value is the serialized receipt;
optional absent fields are omitted. Read-only results carry their domain value
without a new receipt. Send/cancel currently project their original Queue/Control
receipts directly. The deliberate CAS-only Agent state methods return current
authorized snapshots and have no keyed receipt, as documented above.
Readiness is a reconstructible observation, not an additional durable owner.
The currently active Turn still reports the revision captured at its admission.
The response must not call a desired future binding the effective active Turn.

Target error response shape (`details` is not accepted by the initial subset):

```json
{
  "v": 2,
  "id": "request-18",
  "error": {
    "code": "conflict",
    "message": "Harness binding changed",
    "effect_state": "not_started",
    "details": { "current_binding": "13" }
  }
}
```

| Proposed code | Meaning / client behavior |
|---|---|
| invalid_argument | Request failed bounded schema/semantic validation |
| conflict | Expected revision or same-key fingerprint differs; inspect current authorized state |
| permission_denied | Current authority cannot admit the request |
| not_found_or_inaccessible | Do not disclose existence through unauthorized lookup |
| unsupported | This host/version has no such capability |
| unavailable | Known capability cannot currently be realized |
| limit_exceeded | Explicit capacity, size, time or budget refusal |
| unknown_outcome | Possible effect or commit; inspect original custody |
| outcome_compacted | Original identity retained; payload unavailable; do not repeat |
| internal | Bounded public error; diagnostic correlation retained without secrets |

Transport-local timeout/disconnect is a client error with possible uncertainty,
not a fabricated server Failed receipt. operations.get performs authorized
lookup of original custody by operation_ref or original operation_key; a
missing record does not dispatch work. No general "mark successful" repair API.

Typed details may include an authorized current revision, a missing capability
or an original receipt reference. Never expose another caller's existence,
source locator, hidden grant or secret through conflicts and diagnostics.

## 6. Definitions, preparation and activation

### Implemented normalized composition and frozen native bindings

Available through `aw_control::wire::harness` (also re-exported by
`aw_control` and `aw_client::contracts`) and the opt-in `aw-host/harness`
feature. This provides local metadata preparation and native custody. The four
durable candidate methods below now expose server-issued revision refs through
Control, the attached SDK and MCP. Initial native adoption, binding reads and
compatible activation through the original adopted Agent driver are implemented
below. Explicitly prepared ordered Hook replacement is the current native extension; other executable component families remain separate foundation work.

| Public value | Meaning |
|---|---|
| `ComponentRef` | Exact role, owner namespace, local registration/definition ID, owner-issued revision token and positive contract version |
| `ComponentBinding` | One exact component plus its exact dependency references |
| `HarnessDefinition` | Schema/name, ordered instruction text, context/strategy/route/toolset slots, an optional model tool allowlist, original Budget limits, typed settings, complete declared component graph and schema-2 ordered Hook selection |
| `NormalizedHarness` | Validated immutable definition; borrowed inspection, canonical encoding and semantic diff |
| `HarnessDiff` | Changed top-level fields, setting keys and logical components; dependency changes count |
| `FrozenComponents<T>` | Trusted immutable installed descriptors with the host's original concrete native bundle |
| `HarnessResolution<T>` | Normalized metadata and digest, exact missing references, and optional retained `PreparedHarness<T>` |

The optional `tools` field narrows the model declarations from the selected
Toolset. It accepts up to 32 distinct tool names in any order. Normalization
sorts the names. An absent field preserves the original canonical encoding and
inherits the host selection. An empty array selects no tools. In derived edits,
omission retains the base policy and `changes.tools: null` restores inheritance.
A policy-only diff reports the `tools` field and has no changed components.
The receiver intersects names with its installed Toolset, its current grants
and availability. A named composite tool keeps its own execution authority.
[Authoring example](../../../examples/sdk-client/README.md#choose-the-childs-tools)

The four primary slots reuse `ComponentRef`; validation enforces their roles.
There is no universal component invocation trait. Existing pipeline and routing
revision IDs remain exact owner references; their definitions are not copied.
The owner must issue a stable implementation/definition revision. A resettable
registry counter or equal display metadata cannot authenticate native identity.

In a Rust fork, `draft.repin_component(&original.route, "model-route-v2")?`
updates that exact declaration wherever selected or referenced as a dependency.
It keeps the interface version, dependency structure and Hook order. A missing,
stale or ambiguous pin leaves the draft unchanged. This local edit neither
resolves code nor publishes a revision; prepare and activate remain explicit.

Normalization rejects unsupported definition schemas, invalid roots, duplicate or
conflicting logical bindings, undeclared exact dependencies and cycles. Limits
convert to the existing `aw_agent_kernel::envelope::Budget` and use its validator;
this adds no budget or scheduling owner. Settings are a closed Boolean/text/
unsigned-decimal union. They do not set credentials, grants or runtime state.

Bounds: 64 components, 32 dependencies per component, 16 instruction contributions
with 64 KiB total text, 64 settings with 4 KiB per text value, and 128 KiB total
encoded definition/manifest. A counting writer enforces the encoded bound without
allocating a full output buffer. Duplicate JSON setting keys are rejected.

Schema-1 canonical JSON keeps its original field declaration order and omits
`hooks`; its bytes and digest are unchanged. Schema 2 requires `hooks: Some(...)`
in Rust and an explicit JSON array, including `[]` for no selected Hooks. Schema 1
requires absence. Present `null` is rejected; schema-2 absence is invalid. At most
32 unique, exact declared Hook references are accepted, with no implicit latest
lookup. Normalization preserves their supplied order. Generated schemas expose
versions 1–2 and the optional bounded array; semantic validation enforces their
cross-field relationship.

Settings sort by key; component and dependency sets sort by role, owner, ID,
revision and contract version. Role order is Context, Strategy, Route, Toolset,
Tool, Hook, Action, Resource, View, Event, EventHandler, State, Setting, Evaluator,
Provider, SourceDriver, SandboxDriver, VaultProvider. Instruction order and exact
text/whitespace remain unchanged. Existing optional collections normalize to
empty values; `hooks` keeps the versioned absent/explicit distinction above.
No floating-point or arbitrary JSON values participate.
Changing these canonical rules requires an explicit definition-schema transition.

`NormalizedHarness` can serialize but cannot deserialize unchecked.
`HarnessDefinition::schema()` under the `schema` feature describes the portable
authoring shape; `normalize()` additionally enforces semantic and UTF-8 byte
bounds. `NormalizedHarness::digest()` shares the same metadata identity across
native preparation, durable custody and client verification:
SHA-256 over ASCII `aw.harness.definition.v1` for schema 1 or
`aw.harness.definition.v2` for schema 2, one NUL byte, then canonical JSON.
Semantic diffs include `definition_schema` and `hooks`; order changes are visible
even when the declared graph is identical. The changed-field list stays bounded
to nine unique sorted fields. The digest identifies metadata; it is not an
authorized revision reference.

```rust
// aw-control with wire; aw-host with harness.
// The application supplies exact metadata and its original typed owner handles.
let installed = aw_host::FrozenComponents::new(bindings, native_handles)?;
let result = installed.prepare(definition)?;
let summary = &result.summary;
let digest = summary.digest();
let missing = summary.missing();
if let Some(prepared) = result.prepared {
    let handles = prepared.components(); // &T, no serde/Any or per-call lookup
    // Explicit invocation still follows each original owner's contract.
}
```

`FrozenComponents::new` reuses the shared graph validator. The trusted host
attests descriptor-to-handle correspondence before freezing the bundle; this
constructor does not prove code identity. Preparation compares every exact
binding and dependency manifest. An absent exact pin returns Unavailable with
the normalized definition still inspectable. A matching pin with a different
dependency manifest fails, preventing a caller from hiding required components.

Ready results share immutable metadata and retain the original bundle by Arc.
Neither the bundle nor its handle types need serde or Clone. Preparation never
calls implementations, discovers extensions, probes providers, starts processes,
mutates Store or changes grants. Retaining the bundle may conservatively retain
unused installed handles; retirement and invocation authorization stay with
their original owners.

### Implemented preparation from coherent native snapshots

`FrozenComponents::from_snapshot(bindings, snapshot, resolve)` adds checked
native construction over one owned `ExtensionRegistrySnapshot`. The existing
graph validator runs before the trusted resolver callback. `SnapshotResolver`
borrows that graph and snapshot for the callback; it creates no registry or
execution owner. The callback remains trusted Rust and should perform only
resolution and native bundle construction.

A checked installation (`from_snapshot` or `from_resolved`) may inventory several
revisions of one logical component. The same graph bounds apply to the whole
inventory; each exact pin has one manifest and each dependency names an exact
entry. A candidate and the opaque `FrozenComponents::new` constructor still
require a single pin per logical component. No canonical or wire format changes.

| Typed resolver method | Result | Required registered role |
|---|---|---|
| `event_type(&component, &key)` | `EventKey<T>` | `Event` |
| `event_handler(&component, &key)` | `Arc<H>` | `EventHandler` |
| `hook(&component, &key)` | `Arc<H>` | `Hook` |
| `context(&component, &key)` | `Arc<P>` | `Context` |
| `view(&component, &handle)` | `Arc<V>` | `View` |
| `state(&component, &key, &expected_contract)` | Original `Arc<T>` | `State` |

Each method checks the exact declared `ComponentRef`, role, owner namespace,
local ID and contract version against its original typed registration. For Event,
EventHandler, Hook and View, `contract_version` is the registered `schema_version`.
Context and State use their descriptor's native `contract_version`; State's
stored-value `StateContract::schema_version` belongs to the expected owner contract. Private
registration identity is validated through the supplied snapshot, so a foreign,
aborted or later registration cannot satisfy an older snapshot by matching
public metadata. View owner/ID comparison preserves the original namespace
split; dots in an owner cannot be reinterpreted as part of the local ID.

All declared Event, EventHandler, Hook, Context, View and State bindings must be resolved
before construction succeeds. Repeated successful resolution is allowed. Any rejected
lookup poisons construction even if the callback catches its error. Other roles
keep the existing trusted native attestation contract; their implementations
remain with their original owners.

```rust
// Exact metadata and typed keys come from the trusted native installation.
let installed = aw_host::FrozenComponents::from_snapshot(
    bindings,
    registry.snapshot()?,
    |resolve| {
        Ok((
            resolve.event_type(&event_ref, &event_key)?,
            resolve.event_handler(&handler_ref, &handler_key)?,
            resolve.hook(&hook_ref, &hook_key)?,
            resolve.view(&view_ref, &view_handle)?,
            resolve.state(&state_ref, &native_state_key, &state_contract)?,
        ))
    },
)?;
let result = installed.prepare(definition)?;
```

The same `Frozen<T>` retains both the resolved concrete bundle and the owned
snapshot. Existing `PreparedHarness<T>` and original Agent native adoption share
that custody; later publication never changes it. Retention includes unused
snapshot definitions and participates in the original conservative View removal
fence. Native invocation still uses `&T` and its original typed handles, without
per-call resolution or wire conversion.

Event, EventHandler and View pins require the owner-issued `ComponentVersion`
on the exact native registration, not just a matching schema or publication counter.
A schema-only registration remains usable directly, but cannot satisfy checked
preparation. Event payload schemas, handler descriptors and View codecs do not
change. Hook, Context, Strategy, State and driver pins likewise check the registered
implementation. State also checks the expected `StateContract`. Dependency
declarations and arbitrary fields of `T` remain host assertions.
Snapshot retention supplies no grants or runtime readiness; it does not install
code over MCP or replace an Agent's actual component implementations.

### Implemented native State declarations and original owner handles

`ExtensionRegistry::states()` composes native State declarations into the original
atomic publication root. `ExtensionRegistration::state` accepts the application's
original `Arc<T>` and returns `NativeStateKey<T>`. The key types an owner/service
handle, keeping the future DL-200 `StateKey<Value>` and `StateSnapshot<Value>` names
and value/sequence semantics distinct.

| Declaration | Meaning |
|---|---|
| `StateContract::{owner, namespace, key}` | Original logical state identity, separately attested by the trusted host |
| `StateScope::{Agent, Run, Revision, SharedService(name)}` | Intended allocation/sharing scope; actual instance binding stays with the original owner |
| `StateContract::{schema_version, semantic_contract}` | Stored-value schema and declared semantics; equality does not establish safe mutable sharing |
| `StateDescriptor::{extension, id, implementation_revision, contract_version}` | Exact native component identity and binding interface version |
| `NativeStateKey<T>` plus registration revision | Private exact registration identity and concrete Rust owner type |

```rust
let key = registry.register("example.native", Some(expected_root_revision), |entry| {
    entry.state("memory", "native:1", 1, contract.clone(), owner.clone())
})?;
let original_owner = registry.snapshot()?.state(&key)?;
```

The declaration validates bounded identifiers and positive independent versions.
Rejected contributions abort the complete root transaction even when caught.
Foreign or abandoned equal-looking keys cannot alias current registration; an old
snapshot cannot resolve a later entry. Lookup retains the original allocation via
`NativeDefinition::from_arc`, without invoking owner methods or serializing values.
The existing State facade offers exact typed lookup, descriptors/readers and
conservative withdrawal. Explicit expected-publication registration uses the
original root CAS, with no separate State publication owner.

Withdrawal requires original root/facade/reader/snapshot release and uniqueness of
the registered owner's actual Arc, including preexisting Weak handles. Nested
application aliases, logical users and checkpoints remain the original owner's
responsibility; handle withdrawal does not prove physical state retirement.

### Native State writes

After attaching its journal, a host may bind one registered Write Tool to an
application-owned `Arc<Publisher<T>>` with `Agent::bind_state_writer`. The host
allocates one publisher per isolated instance; binding does not copy State.
Give the Tool the resulting `NativeStateWriter<T>`, not the publisher. In its
`Tool::execute_write` callback, it can derive one replacement from immutable State:

```rust
let base = call.snapshot(writer).await?;
let next = decide(&base.value, arguments)?;
let generation = call.replace(writer, &base, next).await?;
```

Both operations check the original journal instance and Session/branch, admitted
access, actor, issuer, current Tool grant and Actor Envelope when present. The
synchronous swap additionally checks the owner's exact snapshot, cancellation
and deadline. Prepare the replacement outside the owner lock. Revoking and
regranting the Tool, or loading another journal, does not revive an old writer.
The returned generation describes the process-local value, not a durable receipt.

The original Tool intent precedes the callback. If the owner disappears after a
swap but before the receipt, the journal reports an interrupted Write requiring
inspection; it neither rebuilds the value nor repeats the swap. State-only Tools
must refuse ordinary `execute` rather than falling back to an unfenced mutation.
For an adopted harness, enroll through the checked preparation instead:

```rust
let writer = prepared.bind_state_writer::<Value>(&agent, &actor, "accept_decision", &state_ref)?;
```

The selected Toolset must include the Tool and directly depend on `state_ref`.
Register the concrete owner for the intended scope:

- `StateScope::SharedService(name)`: register the original `Arc<Publisher<Value>>`
  to share one process-local value intentionally.
- `StateScope::Agent`: after attaching the journal and binding the execution owner,
  register `Arc::new(agent.allocate_state(initial)?)` for that Agent. Each explicit
  allocation starts at generation zero. Keep the owner for inspection and compatible
  re-enrollment; a different Agent binding or journal cannot enroll it. After a
  reload, inspect the original effects rather than initializing a replacement as recovery.

Both the fixed base and Toolset must still belong to this installation; matching
metadata alone is insufficient. Replacing the binding invalidates the writer
even if only instructions changed. Enroll explicitly against the successor.
Neither preparation nor enrollment initializes, copies or migrates a value.
On a fresh receiver, `bind_native` returns `Unavailable` for an existing binding
whose durable graph declares any State. The graph proves neither the prior value
nor its recovery, even for a named shared service. The binding remains inspectable;
the Queue cannot claim its Input. An in-place SQLite restore also retires the
old native receiver: Queue claim and Turn admission compare the journal’s original
Store Process with the live one, even when the pin and branch head match. The same
check guards loaded context, including fixed side/title Prompt projection before
an auxiliary intent. Native adoption checks that Process on the connection committing
the binding: a restore during preparation cannot publish an initial selection from
a stale receiver. Factual settlement still goes through its original owner. A fresh
journal cannot be loaded into the old frozen Agent to renew it. Restore stateless
bindings on a fresh receiver. Durable State and Run/revision allocation remain open.

### Implemented durable candidate metadata

Persistent Store schema 63 retains immutable candidates. The borrowed native
`Service::harnesses()` facet exposes `list(context, request)`, `prepare(context, key, definition)`,
`get(context, revision)`, `fork(context, revision, proposed_name)` and
`diff(context, before, after)`. Shared control, attached Rust and MCP delegate
to that same Store path. In-memory hosts omit those methods and the binding read from discovery
and return Unsupported if called directly through Control.

`HarnessPrepareReceipt { request_id, revision, digest, scope_agent_ref }` is the
compact durable publication fact. `revision` is a checked, opaque
`HarnessRevisionRef`; its current server spelling starts with `hrev_`.
Clients must not derive it from the digest. `HarnessRevision` adds the complete
normalized `definition`. Fork returns `{ revision, definition }`; diff returns
`{ before, after, diff }`. A stored revision asserts neither installed code nor
executable readiness. Frozen native resolution remains a separate local API.

Only prepare mutates. Its key uses the original stable caller + bound origin
Session/branch namespace, shared with other original operations. Normalized
content is fingerprinted; changed content or a different method under that key
conflicts. A same-key retry returns the original receipt, including after Agent
closure. A different key for the same owner/origin/digest reuses the immutable
candidate but records its own original operation. At most 4096 candidates are
retained per owner/origin; the existing 8192-origin-operation bound also applies.
Fork creates no persistent draft and requires no operation key.

Candidates are private to their stable user owner within the verified Project.
Every access checks current active Project membership/principal state and View
on both the bound origin and the candidate's original Agent. Fresh publication
also requires Contribute and the original workspace writer. An opaque reference
or digest grants no access. The SDK checks that both direct and recovered prepare
receipts match its attached origin; other reads may inspect an authorized
candidate from another Agent in the same Project.

The canonical definition is encrypted in at most two existing 64 KiB vault
blobs. SQL retains bounded metadata and opaque blob refs. Candidate row, original
`harness.prepared` publication and common operation locator commit in the same
original Store transaction. Failed precommit writes clean up only their new
blobs; an uncertain commit retains custody for recovery. No second receipt ledger
is introduced.

Listing reads only the existing creator/origin/digest index and candidate metadata,
not the encrypted definition, name, settings or installation. Each page rechecks
View on both origins and current Project membership. `after` is the exclusive
lowercase SHA-256 digest from the last page, not an authority token or a frozen
snapshot. New candidates before that position require a fresh listing.

Definition reads open existing custody without creating a key, check exact byte lengths,
canonical normalization and digest, and return complete values. Diff authorizes
both revisions in one read snapshot. Original receipt lookup and same-key replay
need no payload decryption. Restart restores inert metadata and never resolves
code, starts an execution, changes grants or selects an Agent binding.

Attached Rust methods are `harnesses_list(ListHarnessesRequest)`, `harnesses_prepare(OperationKey, PrepareHarnessRequest)`,
`harnesses_get(&HarnessRevisionRef)`, `harnesses_fork(ForkHarnessRequest)` and
`harnesses_diff(DiffHarnessRequest)`. MCP tool names use the `aw_harnesses_`
prefix and shared schemas. Near-ceiling definitions may exceed MCP's existing
128 KiB result budget after envelope overhead; the adapter returns LimitExceeded
rather than truncating. The original control/SDK path retains its larger frame
budget for complete inspection.

### Implemented initial native adoption and Turn identity

With `aw-host` features `harness,service`, the trusted embedding calls:

```rust
let binding = service.harnesses().bind_native(
    &context, &agent_ref, revision.as_str(), &prepared, &mut agent,
)?;
```

`prepared: PreparedHarness<T>` retains the concrete frozen native components.
The host attests that those exact descriptors and handles describe this Agent's
already-installed context, loop, route and toolset. Portable matching alone does
not prove code identity. This initial adapter keeps those roots unchanged,
applies ordered instruction contributions as the actual system projection, and
sets the original model-round, tool-call and output ceilings. Settings are
refused until an explicit implementation consumes them. The original Agent
system/output bounds still apply.

The facade checks the stable caller, structural Agent and original journal
scope, then compares the durable definition/digest with native preparation.
`Agent::prepare_frozen_harness` validates an installation while borrowing the
same Agent exclusively. Dropping this guard changes nothing. After Store
publication, `install()` applies the validated fields without another fallible
step. Exact native custody stays alive with the Agent; invocation remains on the
existing owners. No old policy snapshot can restore grants.

Store schema 64 adds an initial binding to `agent_state_current`, with binding
revision 1, plus immutable `run_harness` associations to existing runs. Initial
adoption requires current Manage, Project/candidate authority, workspace writer,
an open lifecycle, structural quiescence and no prior admitted Turn on that
branch. An already selected different revision conflicts. A new native Agent
may restore the exact same binding after restart; that idempotent readback does
not advance the Agent revision. This native initializer has no operation key;
keyed native activation below owns subsequent expected-binding changes.

The frozen Agent retains its exact provider selection and refuses route/model
or registration replacement. Current revocation remains authoritative. Hosted
child/depth ceilings are checked against the original Actor Envelope. Ungated
direct execution requires zero child/depth and no registered Control/Unknown
tool effects; unsupported combinations refuse before execution.

Before context projection or Prompt hooks, the original journal rechecks the
actual invocation actor and exact binding. Final `begin_with_harness` rechecks
inside the original admission transaction and records the association with the
run. A bound Store with an unprepared Agent refuses; it never executes legacy
handles under a new label. Same-context retries must retain their first admitted
harness. Historical runs without a capture remain absent. The unchanged `TurnStart` format
keeps JSONL compatibility; journals without the new port refuse exact admission.

Native `Service::harnesses().binding(context, agent_ref)` returns an optional
binding; `for_turn(context, exact_turn_ref)` reads the original authorized
association. Shared `harnesses.binding`, attached `harnesses_binding(&AgentRef)`
and MCP `aw_harnesses_binding` return
`{ agent_ref, binding: null | { agent_ref, revision, digest, binding_revision } }`.
The field is required even when null. Binding revisions are positive decimal
strings on the wire. `harnesses.for_turn` (Rust `harnesses_for_turn`, MCP
`aw_harnesses_for_turn`) returns `{ execution_ref, binding }` for the exact local
Turn. A missing Turn, an unbound run or a legacy run without a capture returns
null; denied access remains an error. A later activation does not change this
answer. Neither read asserts live readiness.

### Implemented operation constraints

The original operation owner chooses the execution constraint. Applications bind
an existing receipt identity; they cannot supply a pin to override an operation:

```rust
{
    let _attempt = handle.bind_pipeline_attempt_scoped(&run.id, &attempt.id)?;
    // Ordinary Agent execution; the journal resolves and checks this receipt.
}

{
    let _retry = handle.bind_retry_operation_scoped(operation.id.clone())?;
    // Retry execution; the first admitted run supplies the required harness.
}
```

These native guards retain transient owner IDs only. Drop clears their own binding
instance, including on early error or cancellation; it does not alter a durable
receipt or authorize a retry. The pipeline adapter uses the existing feature.
Routing receipts remain independently composable and keep their original checks.

Schema 65 stores three provenance states on original runs:

| Original run association | Meaning |
|---|---|
| Absent row | Historical capture unavailable |
| Null revision and binding revision zero | Explicitly unbound admission |
| Exact revision and positive binding revision | Exact admitted selection |

The migration preserves existing exact rows and does not backfill historical
absence. A retry inherits its first original run's state. New ordinary work uses
the current Agent binding. Existing wire binding reads still return an optional
exact binding; they do not claim that absence proves a captured unbound history.

A new pipeline captures its original target and constraint during admission when
the target is known, or once at first Agent-target intent when it is not. The
original pipeline owns an immutable association. Later steps cannot retarget it
or adopt a newer default. A version marker keeps pre-migration pipelines legacy.
The original attempt owns its one-time target and native-run link; settlement
verifies the actual linked run before advancing the pipeline. The CLI renders a
pipeline template once and captures the effective prompt digest with the target;
the raw pipeline input remains unchanged. A durable retry preserves its already
rendered original prompt.

`TurnJournal::validate_harness(identity, prompt, prepared_pin)` rechecks owner,
input, exact target and native custody before context/Prompt hooks. Retry also
checks original head, destination and persisted permission. Final admission
rechecks in the existing transaction before recording the native run and its
harness association. Current access to private candidates is required at both
points and before every provider invocation. An active original run retains its
own constraint when the future default or admission hold changes. Carried binding
revisions describe the original selection; they do not advance a retry branch's
current default. Admission takes its transient bindings before scheduling the
blocking transaction worker, so cancellation cannot turn it into ordinary work.

This establishes selection and admission semantics. Routing/planner source
integration and expected-binding activation are recorded below. Automatic
reconstruction of missing native implementations, overlapping older closures
and broader component integration remain foundation work.

### Implemented routing and source decision constraints

With the existing `aw-store/routing` feature, bound native admission accepts
the complete original evidence:

```rust
let operation = handle.routing_admit_resolved(
    &input, RoutingSelectionSource::Fixed, target_id,
)?;
let _route = handle.bind_routing_operation_scoped(operation.id.clone())?;
// The selected original receipt is checked again by the working Turn journal.
```

For classified strategies, `handle.routing_admit_classifier(&input)` records
intent metadata; the existing routing executor and journal own classifier
execution and selection. Working binding requires a
selected receipt. These native methods add no shared Control or MCP capability.

The bound handle resolves existing owner IDs inside admission. An active source
Turn retains precedence; otherwise a pending pipeline supplies its captured
constraint, and ordinary new work uses the current default. A new route cannot
replace a same-context retry's original route. Schema 66 records the source
constraint on the original routing operation with the same Legacy/Unbound/Exact
semantics as original runs, without historical backfill.

Before Prompt and again during working admission, the journal verifies original
actor, Session/branch/head/revision, unconsumed selected receipt, account/model,
and the canonical routing evidence reconstructed from the effective prompt and
immutable strategy. Workflow and routing constraints must agree. The actual
working Agent must retain matching native preparation. The CLI performs that
preflight before constructing providers or paying for classification.

Classifiers and planners execute their own fixed tool-free protocols. Their
source candidate is reauthorized at existing hook/provider boundaries; it is not
an inherited native implementation. Planner source provenance is read through
its existing original parent Turn coordinates, so no duplicate planner harness
table is necessary.

Child routing additionally checks the original reserved allocation, active parent
Turn, retained route/source constraint and deadline before hooks, paid budget
reservation, provider invocation and consumption. This applies to provisioning;
independently running child model attempts retain their existing child lifetime.
Revoked access cannot erase factual provider usage during settlement.

`BudgetJournal` forwards both original harness ports. Child Agents retain their
own instructions/tools/limits and do not acquire a parent pin by inheritance.
`Agent::frozen_provider_selection()` returns the revalidated retained native
selection, or absence for an unbound Agent. Frozen routing uses that handle
without registering a replacement or selecting a fallback. Child routes also
avoid replacing a provider account already held by their parent.

### Implemented exact routing Hook admission

`Agent::routing_executor()` captures an adopted Agent's exact effective Hook chain
and native custody. Its read-only `HarnessExecutionScope` pairs the original
`AgentExecutionBinding` with `HarnessExecutionPin`; public accessors expose only
that evidence. The factory refuses an adopted Agent without its execution binding.
Unbound Agents and explicit `RoutingExecutor::new` retain fixed-host construction.
Neither factory nor a cloned executor retargets itself after later activation.

The existing `RoutingJournal` adds `authorize_with_harness` and
`begin_with_harness`, each accepting the original input, invocation identity and
`Option<&HarnessExecutionScope>`. Default implementations support fixed execution
and reject a supplied native scope. The executor passes its captured scope at all
existing authorization fences and original paid begin. Store validates canonical
Agent, Session/branch and exact immutable routing constraint, including current
private-candidate access; a matching candidate on another Agent is insufficient.

This selects only the classifier's existing Routing Before/After Step Hooks.
Its fixed tool-free messages, candidate set, independent provider identity,
output bounds, cancellation and paid-result settlement remain unchanged. Existing
auxiliary Defer refusal remains. `BudgetRoutingJournal` forwards exact scope while
preserving original parent/allocation/budget checks and uncertain-effect handling.

Original paid begin commits a local `routing.classifier_started` admission fact
with the original attempt, lease and operation state. It is excluded from generic
commit-event paging and semantic export. Owner-authorized native inspection uses:

```rust
store.routing_harness_admission(&actor, &operation_id)
// Result<Option<RoutingHarnessAdmission>>
// RoutingHarnessAdmission { attempt_id, harness: Option<HarnessBinding> }
```

| Result | Provenance |
|---|---|
| `None` | No captured admission fact; source provenance alone does not identify the Hook mode |
| `Some` with `harness: None` | Explicit fixed-host classifier admission |
| `Some` with exact `HarnessBinding` | Exact managed selection admitted on the original Agent |

The read checks original operation ownership, current Session/candidate authority,
local Store identity and exact operation/attempt/scope consistency. Historical
inspection does not require the branch head to remain unchanged. Source constraints
remain separate; old rows are not backfilled. Existing routing quiescence still
blocks activation while work or an unconsumed selection is outstanding. No Store
migration, wire/MCP operation, continuation owner or general retirement change.

### Implemented exact planner Hook admission

`Agent::planner_executor()` captures the adopted Agent's ordered fixed-host plus
selected Hooks, original execution binding, exact pin and native custody. Routing
and planning share one small private capture value; their executors, protocols and
journals remain separate. Unbound factories and explicit `PlannerExecutor::new`
retain fixed-host behavior. Unsupported journals reject a supplied native scope.

`PlannerJournal::authorize_with_harness` and `begin_with_harness` use the same
read-only `HarnessExecutionScope` contract as routing. All five existing fences
and original paid begin receive the captured scope. Store checks canonical parent
Agent/Session/branch, then validates the exact run already established by
`require_active_parent_turn`. Its immutable run constraint takes precedence over
a later desired selection. Existing actor, root, deadline, evidence, strategy,
branch and provider checks remain authoritative.

The planner retains its own tool-free messages, allowed roles, bounds, provider,
parsing and cancellation. Only its existing Planner Before/After Step Hook chain
changes. Begin still reserves the original delegation-model budget and starts the
same planner operation in one transaction. That transaction appends a private
local `planner.started` fact with original operation/root/run/Session/branch/Turn
identity, paid ordinal and explicit fixed/native selection. No second attempt
owner, table or migration is introduced; paid settlement remains unchanged.

```rust
store.planner_harness_admission(&actor, &operation_id)
// Result<Option<PlannerHarnessAdmission>>
// PlannerHarnessAdmission { parent_run_id, ordinal, harness: Option<HarnessBinding> }
```

Outer absence is uncaptured/historical; inner absence is explicit fixed-host
admission; a binding records exact managed admission. The read requires original
operation ownership and current Session access. Native evidence additionally
requires current private-candidate authority and the exact original run pin. It
checks local Store/fact/operation/root/run coordinates and the original ordinal,
without requiring the old parent Turn or branch head to remain current. Generic
event pages and semantic export omit the local fact.

Existing active-parent and outstanding-planner activation blockers remain intact.
This qualifies the existing native SDK/Store path; it adds no CLI workflow or
shared Control/MCP operation. Reviewer, Summary and side/title admission are below.
General older-closure overlap and continuation/state retirement remain separate work.

### Implemented exact reviewer Hook admission (`dfa016a`)

`Agent::review_executor()` captures the adopted parent Agent's fixed-host prefix,
selected Hooks, exact scope and native custody through the same private capture
value used by routing/planner. Unbound factories and explicit `ReviewExecutor::new`
remain fixed-host. `ReviewJournal::authorize_with_harness` and
`begin_with_harness` carry the captured scope at all five existing fences and paid
begin; unsupported journals reject supplied native scope.

Store validates the canonical original parent Agent and exact active parent run
constraint. Existing guardian identity, root/deadline, policy text/digest, objective,
input/source kind/digest, immutable joined evidence and strategy checks remain
required. Reviewed child Agents and a later desired binding cannot replace the
parent execution scope. Guardian Step Before/After is the only selected seam;
fixed tool-free messages, provider, bounds, cancellation and Defer rules stay intact.

Original paid begin reserves the existing model ordinal and starts the same
review operation, appending a local `review.started` fact in that transaction.
The original review operation already owns immutable policy/evidence identity;
the new fact does not copy that text or create another review/attempt owner.

```rust
store.review_harness_admission(&actor, &review_id)
// Result<Option<ReviewHarnessAdmission>>
// ReviewHarnessAdmission { parent_run_id, ordinal, harness: Option<HarnessBinding> }
```

Outer absence remains uncaptured/historical; inner absence means explicitly
fixed-host; a binding means exact native admission. Current original ownership,
Session access and private-candidate authority protect inspection. The getter
checks local Store/fact/operation/root/run/Turn/ordinal identities against retained
original rows, including after parent completion. Generic event pages and semantic
export omit the local fact. No policy or joined-evidence text is returned here.

A parent Turn can finish while paid review work remains unsettled. Both original
harness adoption and activation predicates therefore also check `review_operations`
for the exact parent Session/branch in `admitted`, `started` or `unknown` state.
This uses existing rows and indexes, with no migration or lifetime manager.
Settled verdicts, including `waiting_human` and `needs_evidence`, do not by
themselves hold native execution custody. All other existing blockers still apply.

Paid settlement, one-time human decisions and immutable release receipts retain
their original owners. This extends native SDK/Store review only; it does not
change the separate `PolicyGuardianJournal` policy-admission path or add CLI,
Control or MCP methods. Summary/ContextFlow and side/title Step admission are below.
General overlapping closures and continuation/state retirement remain separate work.

### Implemented exact Summary Hook admission (`dfa016a`)

`Agent::summary_executor()` captures the original target Agent's fixed-host
prefix, selected Hooks, exact native scope and retained custody. Explicit fixed
constructors and unbound factories keep their existing behavior. Scoped
`SummaryJournal::authorize_with_harness` / `begin_with_harness` defaults reject
unsupported managed execution before intent or Hooks.

The immutable `ContextPlan.target` selects the canonical Agent, Session and
branch. Source snapshots remain evidence and disclosure dependencies; they do
not choose this native owner. Summary has no parent run. Each execution fence
checks the captured pin against the target's current binding and revalidates
original plan/source/release/account authority. Historical admission inspection
uses the retained pin independently of a later desired binding. Generation still
allows target head movement; application retains its separate exact head/revision
CAS and cannot silently rebase or regenerate a candidate.

Managed Summary must establish original durable intent **before its first Hook**:
there is no earlier admitted operation or active parent Turn to hold that boundary.
Initial authorization is cancellation/deadline bounded; begin is awaited outside
that race. Original `context_operations` and process ownership then hold custody
while Before Hooks, provider work and After Hooks await. A failed/cancelled/timed-out
Before phase settles empty output through original finish and returns its error.
Fixed execution retains late begin. No branch writer or admission lock is held
across these awaits.

The original transaction allocates the Session-global invocation ID, ordinal 1,
and a private local `context.generation_started` fact. It creates no conversation
Turn/node or second attempt owner. This fact proves selected-chain **admission**,
not that a Hook or provider ran. Existing usage accounting counts admitted model
intent; an early Hook refusal can therefore retain an attempt with unknown usage
and zero actual provider calls. No zero-token provider metadata is fabricated.

```rust
store.summary_harness_admission(&actor, &operation_id)
// Result<Option<SummaryHarnessAdmission>>
// SummaryHarnessAdmission { turn_id, ordinal, harness: Option<HarnessBinding> }
```

Missing historical/manual evidence, explicit fixed admission and exact native
admission remain distinct. Original ownership, current plan/source/release access,
local Store/operation/plan/target/invocation coordinates and retained candidate
authority protect the getter. Generic event pages and semantic export omit the
local fact. Final artifact creation requires that fact and rechecks current
plan/candidate authority inside the original transaction; denied output still
settles factual provider metadata.

Both original harness quiescence queries include `started` ContextFlow operations
for the exact target. Schema 67 adds only target and plan/state indexes on existing
tables. Original process recovery changes abandoned/fenced work to `interrupted`;
it no longer holds this admission boundary, but usage may remain unknown and
replay stays forbidden. This does not prove physical callback retirement or close
general older-closure overlap.

This slice extends the existing native SDK/Store Summary path. It adds no
ContextProgram, model-based pure preparation, Control/MCP method, source release
or application authority. Side/title Step admission is below; overlapping closures,
continuation/state retirement and full HP-1–3/V1–V7 remain open.

### Implemented exact side/title Step admission (`dfa016a`)

`Agent::auxiliary_executor()` captures the original Agent's ordered fixed-host
prefix plus selected Hooks, native scope/custody and original `TurnJournal` as a
read-only context validator. Native construction requires that original journal
and execution binding. `AuxiliaryExecutor` is now configured and `Clone`; explicit
`Default` is empty and preserves independent policy-guardian/delegated behavior.
The CLI side/title path uses the original Agent factory. Title normalization and
publication retain their existing caller; inference itself appends no history and
changes no title.

New `DecisionKind::Side` / `Title` Before and After use the existing immutable
Step Hook vocabulary. Before evidence is the original input digest; After evidence
is the complete candidate text. Both run after original durable auxiliary begin.
Fixed `Agent::auxiliary_messages` Prompt preparation remains separate and unchanged.
Selected native Prompt inheritance is qualified below through the same auxiliary
owner; no additional provider loop is introduced. Unsupported scoped AuxiliaryJournal
ports fail closed before admission.

Every native fence checks exact canonical Agent/Session/branch, current desired
pin and retained input/kind/provider identity. The original Agent context validator
continues to check its cached head/revision and current source, Sandbox and
model-account authority across awaited work. Provider selection is revalidated
around the same boundaries. Existing tool-free/output bounds and Defer refusal
remain. Begin and finish are not raced with cancellation; refusal after intent
settles through the original owner and preserves real metadata after a paid call.

The original `AuxiliaryJournalHandle` remains the sole operation owner, now in
`aw-store/src/auxiliary.rs`. Versioned `auxiliary.started` facts retain exact target,
stable actor owner, input/provider identity, native pin and original Process
incarnation/generation. Original `auxiliary.finished` facts settle that operation
exactly once. Native facts are local-only; fixed receipts retain their existing
visibility. There is no second operation table or lifetime manager. One-shot
handle use is not a client request replay key: constructing a fresh journal is a
new explicit attempt.

```rust
store.auxiliary_harness_admission(&actor, &operation_id)
// Result<Option<AuxiliaryHarnessAdmission>>
// { kind, harness: Option<HarnessBinding>, outcome, meta, error }
```

The bounded private read authorizes the original stable owner, current Session
access and retained candidate. Historical uncaptured absence, explicit fixed use
and exact native selection stay distinct. It exposes original settlement metadata
because generic event pages and semantic export omit native local facts. Auxiliary
metadata is not newly included in Session `usage()` aggregates.

Both original harness quiescence predicates now find unmatched auxiliary starts
for the exact target, including fixed work without a parent Turn. Terminal lookup
matches operation, Session, Store and actor. Schema 68 adds two partial expression
indexes on those original facts. Original Process recovery appends an interrupted,
failed terminal only for dead/fenced owners; metadata remains unknown and no model
is replayed. Direct mode refuses legacy unowned pending intent; authoritative
owner recovery can interrupt it. A late handle cannot overwrite that terminal.
Physical callback retirement and general overlapping-closure rules remain open.

Final output authorization retains original stable owner, Session and candidate
checks inside settlement, while factual paid metadata survives output refusal.
Separate policy-guardian/delegated selection, continuation/state retirement and the
full HP-1–3/V1–V7 exit remain independent.
Actual validation and limitations are recorded in the latest TODO checkpoint.

### Implemented selected native auxiliary Prompt inheritance (`c36009d`)

The original Agent factory captures the fixed-prefix length alongside the existing
Hook vector and native custody. Its auxiliary executor dispatches only the selected
Prompt suffix after original durable `begin_with_harness` and invocation proof.
Fixed host Prompt Hooks still run once in `Agent::auxiliary_messages`; Side/Title
Before and After Steps retain the full fixed-plus-selected chain.

A nonempty native suffix requires entirely public context ending in the original
User message. Its content is passed verbatim as Prompt identity; no backward search
or arbitrary-message inference occurs. Provider-private continuation is rejected
before callbacks. The existing Prompt validator permits bounded system-prefix
contributions while preserving input identity and every accepted message.

The projected messages live only in this invocation. Provider selection, original
context/source authority and exact native admission are rechecked after projection,
then the existing Before Step and provider path continue. Cancellation, timeout,
invalid input or Hook rejection flow through the original admitted settlement with
no fabricated provider metadata. Empty suffixes, explicit fixed executors and
`Default` skip this projection and message clone; independent guardian/delegated
selection is unchanged.

`AuxiliaryInput::digest`, invocation `input_sha256`, original Store authorization
and Before evidence retain the immutable admitted request: kind, public messages,
output limit and timeout. They do not claim to archive the post-Hook provider bytes.
Actual provider messages are a separately validated projection. No new auxiliary
fact, schema, replay owner, input field or execution API is required; device
inference retains its own complete-request digest and receipt checks. This does
not introduce a general ContextProgram or authorize arbitrary View disclosure.

### Implemented typed native instruction projection (`d0b1fd5`)

The public core SDK exposes `InstructionProgram`, `InstructionInput`,
`InstructionProjection`, `InstructionFuture` and `InstructionHook<P>`. This is a
narrow owner-authored instruction contribution through the existing Prompt Hook;
the broader ContextProgram/ContextProjection contract remains a target.

`InstructionProgram::project` accepts borrowed original prompt text and the
existing immutable HookContext provenance and returns an asynchronous typed
projection. Input exposes no accepted history, source payload, resource locator,
View handle or disclosure grant. The program has no new paid-work port. Native
implementations remain trusted code; the API does not establish effect-freedom.

`InstructionProjection::new(Vec<String>)` preserves contribution order and rejects
more than 1,024 prefixes, any prefix over 128 KiB or total text over 1 MiB.
The adapter separately checks the combined original-plus-prefix count and bytes
against the existing context ceilings before constructing prefix messages.
Outputs are rejected rather than truncated. Private fields prevent construction
of other message roles, tools, provider-private fields or replaced history.

`InstructionHook::new(name, program)` implements the existing Extension contract.
It contributes only System text at Prompt, moves the original prompt and message
tail unchanged, and reuses the existing message validator and final dispatch
comparison against the original event. Empty projections preserve the original
message vector; other stages do not invoke the program. Existing deadline,
cancellation, panic and continuation cleanup semantics remain authoritative.

Use the existing exact HookKey, ExtensionRegistry and SnapshotResolver::hook for
publication/preparation/selection. No program evaluation runs during those steps.
The real native R1/R2 fixture proves inert preparation, exact provider projection
and durable-history preservation through the existing activation/restart path.
No new registry, Store fact/schema, wire method or ComponentRole::Context
installation is introduced. Source-backed context still needs original
ContextFlow/journal provenance and current disclosure checks; a View result alone
does not provide them.

### Implemented exact pending-context preparation and admission (`ac016eb`)

`PendingContextCapture` is a native fixed 32-byte owner-issued fingerprint,
with no serde or permission semantics. `PreparedContextBlocks` contains the
original ordered `Vec<ContextBlock>` and optional capture. `None` is legacy
behavior; `Some` explicitly captures even an empty pending set.

`TurnJournal::prepare_context_for_segment(identity, segment)` returns blocks
and capture from the same owner read. Its default delegates existing additional
context and returns no capture. `begin_with_context(start, harness, capture)`
combines the optional harness pin and context observation at original admission.
The default rejects any explicit capture, otherwise delegates ordinary/harness
begin unchanged. Serialized TurnStart and all wire/storage contracts remain.

The Agent retains the initial capture across awaited Prompt callbacks and submits
it once. Existing authority-segment rebuilds retain their original reads and do
not add another admission. BudgetJournal forwards both new ports; wrappers must
preserve explicit capture rather than silently fall back to legacy behavior.

Store preparation always returns a capture, using its original authorized
transaction. Its domain-separated SHA-256 covers Store ID/restore generation,
actor and resolved user, Session/branch/head/revision and complete ordered block
identities, text and source evidence. Original begin reauthorizes current pending
blocks, compares an explicit capture before prompt insertion, then passes that
exact set to original consumption in the same transaction. Legacy begin skips
hashing but still reauthorizes. Mismatch returns Conflict and leaves pending
rows and original accepted history untouched; a fresh preparation can retry.

Consumption still links original artifact facts, dependencies, release derivations
and prompt associations. Current authority is independent of capture equality.
Pending insertion/discard need no branch revision change to be detected. This
adds no table, operation ledger, new execution owner or cached disclosure grant.
General omission/rebase policy, selected order/truncation and Context-role
activation remain separate contracts.

### Implemented durable original prompt-context order (`dc7dce8`)

Store schema 69 adds original ContextFlow-owned `context_prompt_projections`,
keyed by the original prompt node. Its immutable JSON vector contains at most
8 artifact IDs in admitted order, including repeated occurrences and explicit
empty. Existing `context_prompt_attachments` remains the distinct provenance
membership. Recording and reading require exact set agreement with that owner;
repeated identical recording is idempotent, different order is Conflict.

Original admission records the vector in the same transaction as prompt insertion
and consumption. Original evidence reads use it when present; legacy absence
retains prior membership order without claiming exact historical projection.
Migration performs no backfill and does not modify accepted prompt payloads.

Session-tree archive v3 adds `prompt_projection {prompt_node, artifact_ids}`
alongside existing unique `prompt_context` membership. The importer checks bounds,
known artifacts, prompt kind and membership before mutation, then remaps IDs
without sorting/deduplicating the projection. Empty records survive. Original
private/unverified-history and reconciliation semantics remain; archive import
creates no grants, paid receipts or native execution claims. Archives without
exact records retain v1/v2 and remain readable.

Workspace replica v4 adds optional `prompt_projections` records under the original
snapshot hash and a v4 signed transcript domain. An absent/empty collection is
omitted from serialization, retaining v3 bytes/hashes/signatures for legacy
snapshots. V3 cannot carry exact records. Shape checks include prompt/artifact
membership, duplicate prompt rows and the eight-occurrence bound. Original
transactional import compares evidence for every existing incoming prompt before
node insertion: exact order and presence must match, so neither downgrade nor
legacy retrofit can alter prior accepted evidence. New prompt rows record the
incoming vector under original writer/current-authority admission.

Exporters select the new version only when exact records exist. Older readers
refuse that version. JSONL TurnJournal v1 and shared Control/MCP contracts remain
unchanged. This establishes durable all-attachment order, not a general Context
program, omitted-row disposition, arbitrary truncation or new authority.

### Implemented native ContextProgram ordering (`5ee840e`)

The public core SDK exports `ContextProgram`, `ContextInput`, `ContextProjection`
and `ContextFuture`. `AgentBuilder::context_program(program)` or
`shared_context_program(Arc<dyn ContextProgram>)` fixes one trusted native program
for the Agent lifetime. Construction and history loading never execute it.
The existing fresh-execution-identity operation retains this fixed handle with
other fixed host configuration, but no conversation, journal or source authority.

`ContextProgram::project(ContextInput)` asynchronously returns a projection.
Input exposes borrowed `prompt()`, `identity()` and `blocks()` from the original
owner's authorized preparation. It exposes no independent history, View, source
lookup or paid-work port. Native implementations remain trusted code; the trait
cannot promise effect-freedom. The original request deadline/cancellation covers
execution, and callback panics become refusal.

`ContextProjection::new(Vec<String>)` accepts at most eight distinct nonempty
attachment IDs, each at most 128 bytes. IDs refer to ContextBlock.node_id, so
multiple pending occurrences of one artifact remain distinct. Private fields
and the shared `reorder(&mut [ContextBlock])` enforce a complete permutation,
validated before any move. Text, provenance and block identity remain unchanged.
Empty is explicit and valid only for an empty pending set. There is no implicit
omission, duplication, insertion or truncation.

Initial Agent preparation requires `Some(PendingContextCapture)` before invoking
a configured program, including for empty blocks. It validates original input,
block/count/byte limits, applies the permutation before original Prompt Hooks,
and retains original combined-message and final authority gates. Later authority-
segment rebuilds preserve existing behavior and do not invoke the program again.

`TurnJournal::begin_with_context_projection(start, harness, capture, projection)`
combines the original optional pin/capture and optional native projection. Default
journals refuse an explicit projection; absence delegates `begin_with_context`.
Store requires capture before taking original bindings, then reauthorizes and
compares the original fresh pending order inside admission before applying the
same permutation. Prompt insertion, consumption and durable ordered evidence use
that same vector. BudgetJournal forwards all four arguments. Direct journal
callers cannot bypass validation by skipping Agent preparation.

No serde representation, shared Control/MCP method, Store migration or native
Context registration/live replacement is introduced. The existing host-attested
Context component remains unchanged. This is executable native pending ordering;
general selection/disposition/truncation and later-segment semantics remain targets.

### Implemented explicit native Context selection/discard (`51ce053`)

`ContextProjection::with_discarded(selected, discarded)` explicitly partitions
the entire original captured set. Selected IDs carry provider order; discarded
IDs request the existing pending-row discard transition at admission. Their
disjoint union contains at most eight valid attachment IDs and must match every
captured attachment exactly once. Missing, unknown, repeated or overlapping IDs
refuse. `new(ids)` retains complete-order semantics; `reorder` refuses explicit
discard intent. Empty selection requires naming all captured IDs as discarded.

`apply(&mut Vec<ContextBlock>)` validates the complete partition before moving
any originals, leaves selected blocks in requested order and returns discarded
original blocks. Agent preparation drops only these projected copies; the original
capture and complete proposal continue to original journal admission. Native
program execution, pre-callback count/byte validation and final authority remain
over the original full set, including sources proposed for discard.

Store reauthorizes and compares that same full-set capture before partitioning.
The original admission transaction links/consumes selected blocks, transitions
explicit omissions to existing `discarded` state, records original
`context.prompt_discard` audit facts and writes selected-only prompt membership
and exact order. Audit details retain original prompt, artifact and attachment
IDs. Public manual discard keeps its existing idempotent behavior through the
same private transition helper. A later failure rolls back all these changes.

No new schema, wire contract, runtime owner or Context-role activation is added.
Discarded pending application facts stay with the local original Store; they do
not become prompt evidence or a new portable application ledger. Existing archive
and replica formats carry selected full-artifact evidence unchanged.

**That checkpoint retained full text.** Its prompt readback reconstructed full
immutable artifacts from selected IDs. Prefix execution required the exact
per-occurrence evidence extension below; provider-only filtering would have
misdescribed what was supplied. No implicit carry-forward/rebase, new source
lookup or later-segment retention is introduced by subset selection.

### Implemented exact native Context prefixes (`1a6063b`)

`ContextPrefix::new(bytes)` validates a positive byte bound no greater than
`MAX_SUMMARY_OUTPUT`; `text(&str)` requires an exact UTF-8 boundary, length within
the original text and nonblank output. No rounding or clamping. The native value
has no serde/authority semantics. `ContextProjection::with_prefix(id, prefix)`
targets an already selected attachment occurrence; duplicate, discarded or unknown
targets refuse. Bounds align with selected IDs, so repeated artifacts may have
different prefixes. Existing ordering and discard constructors retain full text.

`apply` validates the entire partition and every requested prefix before moving
or truncating any block. Selected text becomes the exact prefix; identity and full
source evidence remain. Discarded originals remain complete. `reorder` refuses
prefix intent. Native full-length requests are valid no-ops; Store canonicalizes
their unchanged result to absent bounds. Original Agent integration, full-set
capture, pre-callback budgets and current-authority checks are unchanged.

Store schema 70 adds nullable `prefix_bytes_json` to the original immutable
`context_prompt_projections` row. Existing rows retain NULL and byte-identical
artifact-ID JSON; no backfill or second fact table. An optional vector aligns with
ordered artifact occurrences: each None is full content, each Some is a strict
prefix. A present vector must have equal length and at least one strict prefix.
Admission compares selected text to immutable artifact text, rejects arbitrary
edits and derives canonical bounds. Shared Store validation/readback reuses the
core UTF-8 rules. Prompt evidence includes exact text and optional `prefix_bytes`
only for shortened occurrences, while retaining full source references.

The provider receives that exact prefix inside the original derived-context
wrapper. ContextBlock/HistoryState and JSONL v1 serialization remain unchanged;
no synthetic marker is appended to artifact text.

Archive PromptProjection and WorkspaceReplicaPromptProjection gain optional
`prefix_bytes`, omitted for full content. Actual prefixes require archive v4 or
replica v5; legacy full exports retain v1–v3/v3–v4 bytes and semantics respectively.
Replica v5 has a distinct signing transcript. Import checks canonical bounds
against immutable artifact text before mutation, retains per-occurrence alignment
during ID remapping, and compares both order and prefix metadata for existing
prompts. Downgrade, retrofit or changed bounds refuse through original owners.

This delivers exact prefix truncation for captured pending artifacts, with
existing explicit discard and selected-only provenance. It adds no new source
lookup, arbitrary editing/range selection, paid compression, live Context-role
activation or later-segment retention guarantee.

### Implemented checked native Context selection (`ba2caac`)

`ExtensionRegistry::contexts()` exposes native Context definitions through the
existing atomic publication root. `ExtensionRegistration::context(id, revision,
contract_version, program)` returns `ContextProgramKey<P>`; its descriptor
records the exact namespace, local ID, implementation token, interface version
and leaf registration revision. Keys carry private registration identity and the
concrete Rust type. Stable implementation tokens remain trusted declarations;
publication counters, matching portable metadata and possession grant no authority.

Registration invokes no Context program. Root publication, rejected-contribution
poisoning, exact snapshot lookup and conservative withdrawal reuse the existing
`StagedRegistry` / `NativeDefinition` owners. Foreign or aborted equal-looking
keys and entries published after a retained snapshot cannot satisfy that snapshot.
Native Arc/Weak handles, readers, snapshots and shared root facades retain the
original withdrawal fence; application state and generalized retirement remain
with their original owners.

`SnapshotResolver::context(&component, &key)` checks the declared Context role,
namespace, local ID, interface version and implementation token, then retains the
exact `Arc<P>`. Every declared Context in `from_snapshot` must resolve, even
when not selected by a particular definition; caught lookup errors poison the
bundle. `PreparedHarness` selects the handle named by the existing
`HarnessDefinition.context` root. `FrozenComponents::new` retains its legacy
trusted fixed-composition contract, but metadata-only preparation cannot replace
a Context implementation.

Original native adoption/restoration stages that checked program through
`FrozenHarnessInstallation::with_context_program` before the existing Store
binding commit. The installed managed program takes precedence over the builder's
fixed fallback and runs once in original pending-context preparation. Dropping an
installation changes nothing. Full capture, current source authority, bounded
projection, original journal admission and immutable ContextFlow evidence remain
unchanged; no new invocation, grant or persistence owner is added.

Live replacement permits the changed selected Context root and selected Hook
bindings while retaining strategy, route and toolset. Every exact ComponentRef
present in both definitions keeps its complete dependency list, including unchanged
Hooks and Contexts. Other bindings stay exact. A changed selection requires its
checked native preparation; an unchanged Context or Hook selection retains the
actual installed handle and custody, including instructions-only updates.

The existing adopted driver resolves a changed Context root even when the entire
component set is identical. Resolution stays outside admission; Store authority,
quiescence and expected-binding CAS stay authoritative. Replay returns its original
receipt without reinstalling handles. Self-MCP during an active Turn refuses before
resolution/enqueue, rather than waiting on that Turn. Original execution captures
and the driver's out-of-lock retention guard now retain selected Context custody;
ordinary Turn execution adds no registry lookup.

This is native Context replacement over the existing shared Control/attached
Rust/MCP activation method. Definition schema 1/2, Store schema 70, archive v4,
replica v5 and JSONL v1 are unchanged by this slice. It does not implement arbitrary
source lookup, editing/ranges, paid compression, later authority-segment retention,
independent guardian/delegated selection, live State value migration or admitted
old/new overlap.

### Implemented admitted Context retention across authority segments (`bfcb442`)

The original Agent retains its initial selected `ContextBlock`s locally for the
active Turn. Later provider-identity changes rebuild from those same blocks and
the original public conversation/current Turn messages. Attachment wrappers,
message IDs, order, repeated occurrences and exact prefix bytes stay unchanged,
including an empty selection. No pending attachment preparation or ContextProgram
callback runs again. Prompt Hooks still run under the current identity, with the
existing authority checks before and after them. Public Turn and journal contracts
are unchanged; this adds no persistent projection owner.

Store's private `ModelContextScope` distinguishes pending preparation from admitted
execution. Ordinary admission, explicit pending projection and auxiliary validation
retain full pending-source/account checks. Active journal/model/segment checks and
same-Turn Control use the admitted prompt dependency closure only after proving the
exact active Run, Session, branch, prompt head and running status. Read-only Control
preflight before a durable Run retains Pending scope; an invalid active Run cannot
fall back to it. Original source, materialized-context, release, disclosure, account
and review gates remain current.
The active-Run harness-constraint lookup also accepts existing current Session and
Agent Control when its append/Submit check denies. Non-denial errors still propagate;
original Run ownership, candidate/pin and subsequent exact segment checks remain.
Initial admission gains no Control-to-Submit conversion. Other participants' pending
attachments remain untouched with their original target CAS; they are neither
consumed nor silently rebased into this Turn.

This qualifies original unfrozen provider-authority transitions. Frozen managed
harnesses continue refusing provider-identity changes. It does not permit mid-Turn
Context reselection, new Context admission during a Steer, interrupted-Turn replay,
arbitrary text edits or wider source selection. No Store/schema/wire/dependency
change is required. The original TurnMachine, journal and Store remain owners.

### Implemented native original-loop scheduling Strategy (`8e8afc4`)

`LoopStrategy` is immutable, validated `ToolParallelism` for the original Agent
loop: bounded read waves, eligible shell parallelism and their existing resource
ceilings. It adds no execution engine or arbitrary callback. `HarnessLimits`
continues owning round/call budgets; ToolPolicy, ToolRegistry, ToolBindingAuthority,
TurnMachine, intents, receipts, cancellation and current grants keep their owners.
`aw_policy::Strategy` remains a separate policy concept.

`LoopStrategyKey`, descriptor, registry facade and reader reuse original
`NativeDefinition`, `StagedRegistry` and ExtensionRegistry publication. The root
exposes `strategies()`, registration contributes `loop_strategy(...)`, and owned
snapshots resolve an exact private key plus contract and implementation revision.
Distinct implementation revisions can coexist; abandoned or foreign keys refuse.
Definitions grant no execution or authority. Existing Arc/Weak/readers/snapshots
retain the conservative withdrawal boundary.

`SnapshotResolver::loop_strategy` resolves every declared Strategy against the
same coherent native snapshot and records sticky lookup failures. Preparation
retains the allocation selected by the existing definition's Strategy root.
Legacy trusted fixed bundles remain supported but cannot replace Strategy using
portable metadata alone.

`FrozenHarnessInstallation::with_loop_strategy` validates the complete resource
snapshot through all original `ToolPolicyLifecycle` listeners before binding CAS.
Rejected or dropped preparation changes neither policy nor listeners. Successful
installation uses their existing non-failing local apply phase. Unchanged selected
Strategy retains its original Arc and custody, even when new preparation offers
another allocation with equal metadata. Execution captures and out-of-lock native
retention include Strategy. A fresh execution identity drops managed Strategy
handles, pin and custody while retaining its existing current ToolPolicy resource
snapshot and shared host lifecycles; it does not reset to pre-adoption scheduling.

Native activation now permits changed selected Strategy, Context and Hook roots.
Every unchanged reference retains its complete dependencies; route/toolset remain
exact. Original CAS/replay, admission/quiescence and current authority remain.
Historical replay never reapplies scheduling. The original adopted driver's
unchanged-composition shortcut compares the Strategy root as well, so a root-only
switch with an identical component graph reaches trusted native preparation.
Configured shared Control, attached Rust and MCP use the existing path; self-MCP
busy refusal still precedes resolution and enqueue.

Actual original-loop tests prove serial versus two-wide read execution, original
intent-before-effect and ordered-receipt behavior, inert rejection/drop and current
grant revocation before the next batch's intents/effects. Host fixtures qualify
checked resolution, lifecycle refusal before CAS, unchanged dependencies, replay,
rollback and exact restart. This slice changes no Store/schema, wire, manifest or
dependency contract. Pipeline/controller Strategy, broader Tool facets, independent
auxiliary selection, admitted old/new overlap and full foundation exit remain open.

### Implemented checked native Toolset selection (`d3cc03a`)

`ToolBindingAuthority::select_tools(&[&str]) -> Result<ToolSelection>` captures
cached registrations from the original ToolRegistry. Selection is bounded to 32
names in canonical order; empty is explicit, duplicate/unknown names refuse.
Registry clones and selections share each immutable registered entry. Equal
names, revision numbers, schemas or even Tool allocations cannot substitute
another registration. The capture retains cached native entries and weak original
authority identity, without actor grants or availability. `specs()` and
`revalidate()` invoke no Tool method; original owner disappearance or registration
replacement refuses. The ToolRegistry remains the sole catalog.

`SnapshotResolver::toolset` maps an exact declared Toolset reference to that capture.
Every declared Toolset must resolve; wrong role, unavailable owner and conflicting
allocations for one reference poison the complete preparation, even when caught.
This mapping of namespace/id/contract/revision is explicitly trusted host
attestation. It is not an ExtensionRegistry registration or an invented Toolset key.
Direct `Tool` dependencies of a checked Toolset must name selected, versioned
native registrations. The component owner is the trusted Host source ID; name,
implementation revision and contract must match. A pin does not grant access or
make the Tool available. Other selected members need not be graph declarations;
Tool declarations outside this edge remain host-attested. No remote pins or
runtime Tool replacement are implied.
DL-200's normative section is **Typed ToolRegistry, runtime ctx.tools**; it does
not define a separate concrete ToolsetSpec DTO or permit ToolLoadout.

`FrozenHarnessInstallation::with_toolset` checks the original Agent's authority,
exact local registrations and the authority's current cached registrations before
Store binding CAS. Rejected/dropped preparation is inert. Installation changes only
the selected model declarations. Unchanged Toolset references retain their actual
installed Arc/custody and complete dependencies. Captured execution and out-of-lock
native retention include Toolset; fresh execution carries no managed Toolset.
Restart must recapture from the restored original Agent's actual authority owner;
an old equal-looking selection is refused even while that earlier owner is live.

Original provider projection intersects selected registrations with current
availability, grants and Envelope authority. Selection filtering precedes Tool
availability callbacks. The selected specs flow through the original provider
request. Existing harness and paid-invocation receipts retain their original owners;
they do not add a durable per-invocation Tool schema vector/hash. Original runtime
callable capabilities remain
independent of model declaration; omission neither revokes grants nor retires Tools.
Before any Tool validation or ToolCall Hook, the original Agent compares the
provider's complete batch with that invocation's actual declared specs. If any
name was undeclared, every proposal takes the original paired no-effect denial and
receipt path; no Tool callback, intent or effect from that batch runs. Original
current-authority, argument-revision, intent-before-effect and factual settlement
checks remain for admissible proposals.

Changed selected Toolset/Strategy/Context/Hooks use existing native/shared
Control/attached Rust/MCP activation. The driver shortcut compares Toolset roots,
including identical component graphs. Replay is observational; fixed host Hooks,
CAS, drain/quiescence and self-MCP busy refusal retain original owners. The Route
boundary below extends the same path without changing account registration.
No Store/schema/wire/lockfile or normal dependency changes. The host fixture adds
the already-existing workspace serde_json as a dev-dependency to implement the
real Tool probe under harness/service without enabling source-effects.

This qualifies native model declarations between Turns. It does not implement all
Extension-scoped registered/callable/visible/set_visible/call facets, dynamic Tool
registration/replacement, exact provider-wire/request-cache integration, grant
changes, arbitrary retirement or overlapping admitted execution. The typed
per-invocation declaration evidence boundary is implemented below.

### Implemented same-account native Route selection (`d9ee39d`)

`ProviderSelection::same_account_registration` compares the original
ProviderAccounts and provider allocations plus the complete InvocationIdentity,
allowing only model to differ. `validate_model_change_from` checks both selections
against one current original account snapshot. No provider method, secret load,
permission publication or new registry occurs. Account replacement/revocation,
foreign pools, actor/payer/custody/version/executor/grant changes refuse.

`SnapshotResolver::route(&ComponentRef, &ProviderSelection)` resolves every
declared Route, revalidates current permission and retains the original selection.
Repeated lookup must identify the same original registration and exact model.
Wrong role, missing lookup and conflicting selections poison construction even
when caught. The Route reference mapping remains trusted host attestation.
For each direct `Provider` dependency, checked resolution requires the local
adapter's owner, ID and version from `ProviderAccounts::register_versioned`.
The grant and adapter pin are read from the same registration snapshot. Ordinary
or delegated registrations cannot satisfy that dependency. No inference revision,
credential, wire identity or new execution permission is implied.

`FrozenHarnessInstallation::with_route` validates the model-only change and
existing AgentOptions before binding CAS. Dropped/rejected preparation is inert;
install updates the original frozen selection and effective model only after CAS.
Agent::set_model is not used: that configuration method can publish new permission.
Unchanged Route refs retain original selection/custody and complete dependencies.
Original execution capture and out-of-lock retirement retain Route custody;
fresh execution inherits current model configuration without managed Route evidence.

Default identity, prompt and step-gated prompt now select the installed Route.
The original adopted driver resolves that selection after accepted activation
commands and before the next Queue claim. Explicit prompt_as and participant
Input authority captures remain exact; no captured Input is retargeted.
Initial adoption, changed-root activation, replay/rollback and exact restart use
the existing native path. Restart captures the restored Agent's actual account pool;
equal-looking old-pool selections cannot substitute.

Original Store Claimed/Accepted custody, unconsumed routing receipts, current
source/account authority and paid RoutingExecutor/RoutingJournal settlement remain
authoritative. Activation still drains admitted work. Fixed host Hooks, unchanged
components, CAS/replay and self-MCP busy refusal retain their original behavior.
No production Store/schema/wire, manifest, lockfile or normal dependency change.

This boundary permits an already-authorized model on the same original account
and provider. Cross-account/payer/executor replacement, dynamic aliases,
classifier-policy selection and participant Route replacement remain open.
No ModelPool exists in current source; ProviderAccounts is the original owner.

### Implemented per-invocation typed Tool declaration evidence (`09e2857`)

`ToolDeclarationEvidence { version: u32, count: u32, sha256: [u8; 32] }`
is an owned, bounded value. Version 1 hashes the exact ordered typed ToolSpec
vector, including host-descriptive effect, after recursively sorting JSON object
keys. List/array order remains significant. SHA-256 binds the domain
`aw-tool-declarations-v1\0`, big-endian u64 byte length and canonical JSON bytes.
The original limits remain 32 declarations and 128 KiB aggregate JSON. Validation
rejects unknown versions, excessive count and a zero digest.

The original Agent computes this once beside the prepared ProviderProjection.
An unfrozen authority-segment rebuild replaces specifications and evidence
together. The exact optional value follows ModelInvocationAdmission,
InvocationStarted and InvocationRecord; segmented admission identity v2 binds its
version/count/digest. Conversation restoration validates present evidence.
`None` remains omitted in serialization and means legacy unknown. An explicit
empty vector has its own stable `Some` digest; history is never reconstructed
from current registrations or grants.

This is evidence of typed prepared input. OpenAI/Ollama wrap function declarations;
Responses, Anthropic and Gemini also adapt fields, and host effect is not generally
sent. The digest is therefore not exact provider wire/request bytes, registration
identity, permission, dispatch proof or billing evidence. Retry and pre-dispatch
failures retain original intent and factual unknown/usage semantics.

The original SQLite journal validates admission/start equality and requires
terminal identity/evidence to match the original ordinal before factual receipt
settlement. Recovery retains the evidence in interrupted_unknown receipts.
Original actor-queue reply witnessing compares identity and evidence; BudgetJournal
forwards the full original entry. No new current-authority gate is added to paid
settlement, and no new ledger, Tool registry, grants or cache is introduced.

Persisted compatibility is explicit:

| Surface | Evidence-bearing format | Legacy behavior |
|---|---|---|
| SQLite Store | Schema 71, reader-contract migration from 70 | No new tables/columns or legacy payload rewrite |
| JSONL journal | Format 2; original gate appends FormatUpgraded before first evidence-bearing entry | Existing header/records remain byte-identical; new evidence-bearing snapshots use header 2 |
| Store archive | Version 5 | Existing versions 1–4 selected when evidence is absent |
| Portable AW stream | Header version 2 | Existing version 1 retained when evidence is absent |
| Workspace replica | Version 6 with signed version transcript | Existing versions 3–5 and raw node hashes/payloads retained when evidence is absent |

Readers reject evidence in downgraded formats, including otherwise valid checksum
or signature fixtures. JSONL append and reload validate evidence and exact original
admission/start/finish relationships; malformed pending evidence, dropped Some and
changed valid digests refuse. Finished Turns match original started declarations.
Existing append-only compaction preserves the format marker. Portable Session's
internal DTO version remains 1; the external AW stream header is version 2.
Private/unverified archive import and existing replica authority remain unchanged.

This does not implement an exact provider request digest, PrefixContentKey/cache,
broader Extension-scoped Tool facets, dynamic registration/retirement, independently
selected auxiliary declarations or overlapping admitted execution.

### Implemented scoped native Prompt Tool inspection (`e5c25dd`)

`HookContext.tools: Option<NativeToolInspection<'a>>` exposes borrowed native
metadata during original Agent Prompt preparation and Tool callbacks. The single `Extension::on_hook`
callback remains; `tool_scope() -> Option<&ToolSelection>` defaults to None.
Trusted host code captures the explicit disclosure subset with the original
`ToolBindingAuthority::select_tools` and supplies it to its native Hook.
This scope is distinct from the harness-selected model Toolset. Neither the
Hook's name nor portable component metadata grants discovery or execution.

| Read | Meaning |
|---|---|
| `registered()` | Cached schemas in the exact host-selected disclosure subset |
| `callable()` | That subset intersected with current availability and original ToolPolicy/Envelope |
| `visible()` | Callable subset intersected with prospective Prompt selection/mask, or actual declarations of the originating model invocation |

Reads return bounded Vec<ToolSpec> metadata and never call Tool::spec again.
The original limit32 and per-registration schema bounds apply; provider128 KiB
aggregate enforcement remains at final declaration preparation, not at inspection.
The private view retains the original actor, registry, policy, declaration boundary
and live AgentStepGate. Editing public HookContext identity cannot retarget it.
Callability and visibility run existing allows_bound on every read, including
after an await. Observed metadata grants no future invocation permission.

Builder configuration, register_host_extension and fixed/managed Hook preparation
validate the scope's exact original owner/registrations before publication.
Dispatch validates again before on_hook, so a changed getter cannot substitute a
foreign capture. Scope probes are panic-caught; callback construction and execution use the
existing timeout/panic wrapper. No registry clone, owned token table or second dispatcher
is introduced. The view borrows original callback custody; it cannot become a
detached static capability. Existing ToolSelection retention remains unchanged.

Prompt visible() is prospective: the original Agent still recomputes actual Tool
declarations and their evidence after the awaited Hook, under original authority.
Original ToolCall/ToolResult instead read actual originating declarations as described
below. Other stages, auxiliary/direct dispatch and observations expose None. Default
Hooks retain None; the typed instruction adapter's explicit opt-in is described below.
Generic dispatch clears an incoming port rather than forwarding another context.

Existing external HookContext struct literals must add `tools: None`; existing
Extension implementations inherit the absent default. There is no serde/wire codec,
Control/MCP method or Process ABI change. Fresh execution identities share the
original authority as before; a reconstructed Agent owner after Store restart
requires fresh captures. The existing native activation scenario qualifies this.

This implements read-only native Prompt inspection. General set_visible replacement
and call, wider role ports, complete invocation scope/causal budgets, ABI3 callbacks and
dynamic registration/retirement remain open. ABI2 stays strict and unchanged.

### Implemented typed instruction Tool inspection (`0897070`)

InstructionProgram::tool_scope() -> Option<&ToolSelection> defaults to None.
InstructionHook delegates it through the existing Extension contract. Trusted
host code supplies the program's exact original capture; native preflight and
per-callback checks retain original ownership and current authority. Preparation
queries scope but never evaluates project.

Programs read optional metadata through existing InstructionInput::context().
Only original Agent Prompt preparation supplies it; generic/auxiliary paths remain
None even when the program declares a scope. No new input field or constructor,
mutable Tool port, registry, wire codec or Process ABI is introduced.

The real native consumer derives bounded System guidance from scoped visible
Tools across A→B→revoked-empty. Original prefix and joined-context bounds, accepted
history, final Tool declarations/evidence and execution gates remain. Independent
native activation/restart also proves scoped registered-but-ungranted guidance.
This authoring capability remains read-only. The separate native Prompt restriction
below supplies no mutation authority to instruction programs; native Tool
invocation remains open.

### Implemented native Prompt Tool visibility restriction (`cf510a2`)

The trusted original ToolBindingAuthority mints a distinct ToolVisibilityScope
through authorize_tool_visibility(names). It privately retains the original
ToolSelection owner/registrations; a metadata capture cannot construct it.
Extension::tool_visibility_scope defaults to None. Existing preflight and callback
checks validate this separate scope before any projection or publication.

HookContext.tool_visibility optionally borrows NativeToolVisibility during original
Agent Prompt preparation. Its restrict_visible(names) method implements monotone
restriction within the capability's scope:

- At most 32 distinct requested names, inside the captured scope and retained
  harness Toolset, currently callable under original allows_bound.
- Requested Tools already hidden by an earlier restriction refuse.
- Invalid requests leave the mask unchanged. Atomic intersection also prevents
  restoration by concurrent borrowed calls.
- Omitted scoped names are hidden; outside-scope registrations remain unchanged.
  Empty hides this scope, not unrelated registrations.
- Fresh Prompt preparation resets the mask. This does not implement arbitrary
  replacement/restoration within one preparation.

One local AtomicU32 follows the immutable original registry order; no global lock,
registry clone, durable state or lifecycle owner is added. Inspection visible()
consults that mask; registered/callable and ToolPolicy grants remain unchanged.
Final original declaration preparation repeats current authority after Hooks and
builds ToolDeclarationEvidence from the resulting exact vector.

Generic/auxiliary/other-stage/observation dispatch provides no visibility port.
InstructionHook neither declares this capability nor forwards an incoming port
to project, including trusted direct calls. Scope probes remain panic-caught;
original callback timeout/cancellation/continuation semantics remain.

External HookContext literals add tool_visibility:None. No serde/wire/Process ABI,
Store schema, manifest or dependency change. General set_visible replacement,
native Tool invocation, wider role ports and complete invocation budgets remain
open. The current native method is deliberately named restrict_visible.

### Implemented scoped native Tool callback inspection (`9477781`)

Original Agent ToolCall and both serial/parallel ToolResult callbacks now supply
the same optional NativeToolInspection to an Extension declaring an exact
tool_scope. The public API is unchanged. A private Copy declaration enum separates
prospective Prompt selection/mask from a borrow of the originating model
invocation's existing ToolSpec vector.

Tool-stage visible() intersects that actual vector, the explicit disclosure scope
and current original allows_bound. An explicit empty declaration slice stays
empty; registered/callable keep their independent semantics. Current Toolset or
a later Prompt mask cannot replace the originating invocation's declarations.
Original authority-segment reprojection replaces specs before later model work;
the callback borrows that existing owner and adds no retained cache.

Dispatch validates declaration mode against the actual event variant before
callback entry. ToolCall/ToolResult never probe tool_visibility_scope and receive
no mutation port, even when the same Hook separately declares Prompt mutation.
Generic/auxiliary/Step/observation dispatch remains unavailable. Original exact
scope validation, timeout, panic, cancellation and continuation handling remain.

ToolCall stays after the whole-batch declaration/current-authority/argument fence
and before durable intents/effects. ToolResult stays after factual settlement;
parallel execution persists every wave receipt before any result callback.
A projected result still passes original per-call limits and current authority
before model publication. Inspection failure cannot rewrite completed effects.

The real companion policy covers callable-but-undeclared refusal before effects,
fresh Prompt restoration, actual serial and two-read-wave redaction, oversized
projection and availability revocation after an await. Explicit branch markers
distinguish the intended veto from a panic-derived denial. Factual receipts remain
unchanged and failed publication reaches no later model invocation.

This adds no invocation grant, registry, journal, Store/wire/Process ABI or new
public field. General visibility replacement, native Tool call, wider role ports,
complete causal budgets and the remaining HP-1–3 gates remain open.

### Implemented scoped ContextProgram Tool inspection (`3486a5a`)

ContextProgram::tool_scope() -> Option<&ToolSelection> defaults to None.
ContextInput privately holds optional borrowed NativeToolInspection and exposes
tools(); the original prompt, identity and authorized blocks remain its inputs.
Programs receive no visibility mutation or invocation capability.

AgentBuilder and fresh execution validate the fixed program's original scope.
FrozenHarnessInstallation::with_context_program now returns Result<Self>, checking
the selected scope before host binding CAS; original host initial/restoration and
activation paths propagate refusal. Common preparation also validates the current
effective Context before copying retained custody. A stateful getter that becomes
invalid therefore refuses replacement too, until the host restores valid scope.
No program projection runs during these checks.

At the original initial Context callback, the existing project wrapper probes the
same panic-caught getter and validates exact owner/registrations again. Its host
borrows original registry, actor, policy, live gate and selected Toolset in Prompt
mode without a mask. visible() is prospective: Context runs before Prompt Hooks
and their visibility restrictions. Original final declarations still recompute
later. Without a native host, the original wrapper clears inspection and never
probes the getter; Invocation mode refuses. Existing project panic, request deadline and cancellation
handling remain.

The recipe operates only on original authorized pending ContextBlocks. Selection,
discard and exact UTF-8 prefixes retain original full-set capture comparison,
admission and source-authority checks. Later authority segments reuse admitted
Context without rerunning the recipe. Metadata does not authorize new source reads
or preserve grants across awaits.

A native consumer uses the same prefix policy with empty versus probe-containing
Context disclosure scopes. Actual restored R1 context remains full while R2 is
compact; original model requests and durable prefix evidence distinguish both.
An independently stale Context capture refuses restart with all other captures
fresh. Core coverage also proves selected A/B guidance, live availability change,
default absence, getter panic and foreign-scope refusal.

The public staging method is now fallible; callers append ? before durable CAS.
No Store schema, wire/Process ABI, normal dependency, registry or lifetime owner
is added. Native Tool invocation, general visibility replacement, wider roles,
independent auxiliary selection, admitted overlap and retirement remain open.

### Implemented finite Job payload-read lifetime (`90c3ff9`)

JobRuntime::payload_read creates a crate-private JobPayloadRead borrowing the
original runtime and ToolContext. It retains the existing namespace generation,
original JobHost Arc, exact Job ID and captured jobs_read binding. This is an
internal operation boundary for canonical unified finite reads, not an authored
Hook port or generic Tool invocation.

Each check uses original owners, in order:

1. Existing generation/host identity, Session/branch, execution owner and both
   invocation/causal-scope cancellation tokens.
2. Exact captured jobs_read binding.
3. Original live Actor Envelope.
4. Original producer plan/grant/runtime proof.
5. Captured jobs_read binding again, then namespace/cancellation again.

The capability retains no runtime/authority guard between Actor and producer
checks; original owner locking remains. The final binding check follows producer
proof because an Agent Graph producer's
original availability callback may itself change authority. Revoke/regrant cannot
renew a held read; a later independent read may capture the new grant. Scope
replacement away and back cannot revive a retained old namespace. Closing an
owner still permits retained-result inspection; only original admission closes.

The existing finite jobs_read branch retains this capability across waits,
checks before projection, validates the complete serialized result and checks
again before original delivered-prefix recording. Original page/encoding/result
budgets and JobManager credit remain; reading never ACKs. The final check and
credit remain separate operations, with the existing concurrency semantics.

jobs_get Process tails use the same boundary. Default denied tails report
tail=denied; explicit denied tails refuse. Cancellation/protocol errors propagate.
Tails never create delivery credit. Legacy job_output and Agent-history routing
are outside this slice. Existing waits retain their original deadline/cancellation
owners; ready output now also refuses cancelled invocation or causal scope.

Three deterministic regressions prove stale scope round-trip, peer revoke/regrant
and cancelled ready output cannot disclose bytes or earn ACK proof. Fresh
authorized reads and post-close retained inspection still work. A borrowed
internal capability does not establish public callback-completion expiry, root
nested-call budgets or a Process invocation scope.

### Implemented typed finite Job read operation (`9db1145`)

Public finite_job_read exports FiniteJobRead<'a>, JobReadEncoding and the existing
OutputPosition/OutputStream types. FiniteJobRead::new(reference) defaults to natural
view, absolute offset zero, configured raw-page default, text and no wait.
Other fields are optional typed view, position, raw limit, encoding and wait_ms.

JobRuntime::read_finite(&ToolContext, FiniteJobRead) asynchronously returns the
existing ToolOutput. It validates reference bounds, original Job profile page and
wait ceilings, Tail+wait refusal, Graph-root constraints and the original
ToolContext extended serialized result ceiling. Raw page size and output size
remain independent; native callers do not serialize a request through JSON.

```rust
use aw_tools_adapter::finite_job_read::{FiniteJobRead, OutputStream};

let output = runtime.read_finite(
    &tool_context,
    FiniteJobRead {
        view: Some(OutputStream::Result),
        limit: Some(4096),
        ..FiniteJobRead::new(reference)
    },
).await?;
```

The original read-specific renderer, Graph projection and stream wait helpers
move into this semantic leaf; Get/ACK reuse the shared stream/status helpers.
JobsTool retains Agent-history routing and wire validation. Its private
read_finite_with_host entry preserves the host captured before an awaited router;
the public entry captures its original host at operation entry.

Both use the existing JobPayloadRead through waits and projection. Full bounded
output validation and final original authority checks precede original delivered-
prefix recording. Success means bytes returned to this native caller, not proof
of later model disclosure. No implicit ACK, new ledger, atomic disclosure
transaction or outer Tool admission is introduced. Native code must supply its
original admitted context or an explicit trusted host operation.

The public integration consumer uses original Agent dispatch and source-bearing
ToolStarted acknowledgment, 512-byte registration limits, exact raw credit,
invalid typed bounds, revoked peer-grant refusal and fresh regrant. Original
Interrupted/no-output failure facts remain. AW's configured wait must narrow its
built-in ceiling; a 2,000 ms fixture rejects 2,001 ms. Agent-history, legacy
job_output, Control mutation and public callback-expiry contracts are separate.

### Implemented typed finite Through-ACK (`e434b0f`)

Public finite_job_ack exports FiniteJobAckThrough<'a> and the existing OutputStream.
JobRuntime::ack_finite_through(&ToolContext, FiniteJobAckThrough) synchronously
returns existing ToolOutput. Fields are reference, optional view and absolute
through; new(reference, through) chooses the natural stream. This is a Control
operation, using the caller's original admitted Control context or an explicit
trusted host Control operation.

```rust
use aw_tools_adapter::finite_job_ack::FiniteJobAckThrough;

let receipt = runtime.ack_finite_through(
    &tool_context,
    FiniteJobAckThrough::new(reference, delivered_through),
)?;
```

Typed entry validates bounded references, original result budget, original stream
selection and Graph-root refusal. JobsTool parses the wire request and delegates
its offset-present branch with the host captured before Agent-history routing.
Omitted-offset Finish delegates to the distinct typed operation below.

The original jobs_ack grant is independent of jobs_read and the wrapper's own
grant. A Read-effect context cannot invoke this mutation. The operation captures
the existing runtime generation/host and exact jobs_ack binding before producer
availability callbacks. Original producer proof remains a preflight check; this
does not claim atomic producer-authority fencing.

Commit reuses ToolBindingAuthority::with_revalidated_binding and the original
Actor with_peer_tool_commit. Inside that fence it tries the original runtime
state lock, verifies exact generation/host/scope/owner and invocation/causal
cancellation, then holds that state through the original JobManager mutation.
Contention refuses before mutation instead of waiting under authority locks;
existing Graph admission can take those locks in the other order. Closing does
not erase retained output or independently prevent its acknowledgment.

The manager still owns exact OutputOwner, contiguous delivered-prefix proof,
zero-byte delivery, monotonic acknowledgment, idempotent replay and journal/
transition fences. There is no second replay ledger. Reading never ACKs, and
revoking jobs_read does not revoke the separate right to ACK already-delivered
bytes.

Error::OutputAckCommitted(OutputAck) in the original manager records a logical
Through-ACK whose later physical cleanup failed. The adapter reports committed
cleanup failure through Transport. Rendering, provenance or whole-result budget
failure after a successful ACK reports committed receipt failure. A faulty Actor
gate failing after the mutation was attempted remains uncertain. None of these
paths claims a proven no-effect denial or authorizes automatic retry.

Generic Tool invocation, Hook/Context execution ports, callback-completion expiry,
complete root causal limits and Process ABI3 remain separate gates.

### Implemented typed finite Finish (`e434b0f`)

Public finite_job_ack::FiniteJobFinish<'a> contains a borrowed reference and an
optional OutputStream view. JobRuntime::finish_finite(&ToolContext, FiniteJobFinish)
synchronously returns the existing ToolOutput. new(reference) omits view: a node
selects all its existing streams; a root selects streams in that same Job, never
independent child Jobs. A Graph root with an explicit view refuses.

```rust
use aw_tools_adapter::finite_job_ack::FiniteJobFinish;

let receipt = runtime.finish_finite(
    &tool_context,
    FiniteJobFinish::new(reference),
)?;
```

Finish is an explicit Control release of unread output. It does not require
Through-ACK delivery proof and never loops over Through-ACK. The original
ToolContext must describe Control; the independent exact jobs_ack binding and
original producer preflight still apply, regardless of jobs_read availability.
Reference/result bounds are checked before mutation. The original wire
omitted-offset branch retains its pre-router host and delegates here.

Both ACK modes use with_finite_ack_commit: original binding/Actor serialization,
nonblocking runtime guard, exact generation/host/scope/execution owner and
invocation/causal cancellation through manager entry. The old with_control_commit
is removed after its final production caller migrates; no second ledger or owner
is introduced. Producer authority is still preflight, not an atomic conjunction.

JobManager::finish_output_for_owner retains stable stream locking and validates
exposure, journal certainty, every known-terminal target, every finished writer
and exact owner lease before any logical ACK. In-flight journal transitions now
refuse even when the selected node is terminal. Empty settled Skip with omitted
view remains unchanged/released; an explicit nonexistent stream refuses.

All selected logical watermarks commit before physical cleanup. A later cleanup
error returns existing OutputAckCommitted(OutputAck), including factual changed
state and incomplete aggregate release; earlier streams may already be released.
The adapter reports committed Finish cleanup failure through Transport. Later
receipt/provenance/complete-result validation failure likewise reports committed
Finish, while a faulty gate failing after manager entry remains uncertain.
Inspect the original owner before deliberate replay; never automatically retry.

The receipt remains ack=all, with original changed/released facts and canonical
provenance. Original manager replay may finish cleanup without acknowledging twice.
Actual Agent admission, independent authority, unread release, original journaled
reconciliation and bounded native-to-wire replay are qualified in the latest TODO.
DL-200 SPEC §27.5's older delivered-only shorthand describes Through-ACK; current
Finish semantics are governed by the original owner and this explicit contract.

### Implemented typed finite Job status (`60a2840`)

Public `finite_job_get::FiniteJobGet<'a>` carries a borrowed reference, optional
revision, wait milliseconds and optional combined tail bytes.
`JobRuntime::get_finite(&ToolContext, FiniteJobGet)` asynchronously returns the
existing ToolOutput. Native callers need no JSON request or private manager wait.

```rust
use aw_tools_adapter::finite_job_get::FiniteJobGet;

let status = runtime.get_finite(
    &tool_context,
    FiniteJobGet {
        wait_ms: 2_000,
        tail: Some(0),
        ..FiniteJobGet::new(reference)
    },
).await?;
```

The finite wire Get branch delegates with its original pre-router host; Agent/Turn
routing remains at the adapter edge. Revision is nonzero compatibility input, not
a finite revision-triggered wait. Observation still ends on selected-node/root
settlement, journal uncertainty, cancellation or deadline, never output arrival
alone. Invocation and original causal cancellation stop observation promptly
without cancelling the producer. Journal uncertainty is factual inspection,
not reconciliation or known terminality.

A small private borrowed read scope captures exact runtime generation/host,
namespace, execution owner and the independent jobs_get Read binding before the
wait. A same-name regrant or namespace A→B→A cannot reopen it. Metadata remains
available without jobs_read or producer payload permission, including while the
original owner is closing. An admitted Control context may compose this Read.

Optional Process tails capture their own original jobs_read binding and producer
proof before waiting. Default denied access stays tail=denied; explicit positive
denied access refuses; tail=0 performs no payload access. Graph roots do not
concatenate logs. Original combined-byte bounds, UTF-8 expansion reserve and
budget/capped/released/unavailable markers remain. Status never grants delivered
prefix credit and never ACKs.

After tail/producer callbacks, final status-plus-tail authorization uses the
original Actor gate's exact combined peer check, followed by callback-free exact
binding/scope/cancellation checks. No runtime lock is held under that gate.
Custom gates need conjunction support to disclose a tail; a default tail falls
back to authorized metadata, while an explicit tail refuses. Metadata-only
observation retains the ordinary Read gate contract. Producer proof remains
preflight; this is not an atomic fence over producer authority or delivery.

Configured reference/profile limits and the original ToolContext result budget
apply to the whole status/provenance/tail projection, including tail=0.
The actual admitted native Finish consumer now uses typed Get to observe
settlement with zero delivery credit, then uses the original explicit Finish.
Independent jobs_get revocation and original journaled reconciliation are tested.
No owner, replay ledger, wire method, dependency or generic invocation port is added.

### Implemented typed finite Job cancellation (`5abaf42`)

Public `finite_job_cancel::FiniteJobCancel<'a>` contains a borrowed explicit Job
reference and optional nonzero revision. The async
`JobRuntime::cancel_finite(&ToolContext, FiniteJobCancel)` returns the original
ToolOutput contract. Known pre-effect denials/conflicts are error ToolOutputs;
interruption and uncertain/post-effect failures remain Errors with factual replay.

```rust
use aw_tools_adapter::finite_job_cancel::FiniteJobCancel;

let receipt = runtime.cancel_finite(
    &tool_context,
    FiniteJobCancel {
        reference,
        revision: Some(observed_revision),
    },
).await?;
// Inspect receipt.is_error; an accepted intent does not prove terminality.
```

The original ControlReplayEntry owner retains Pending/Ready/Unknown state, invocation
identity, literal-request fingerprint and canonical target. Lookup precedes target
resolution and fresh effect admission. Pending/Unknown never repeat an effect.
The wire edge keeps its original fingerprint, including omitted versus null rev,
and passes its existing claim to the finite leaf. Native None means omitted rev.
Shared private job_control functions move the original fingerprint/receipt helpers;
they introduce no ledger or replay policy. Agent/Turn routing remains at the edge.

Exact jobs_cancel Control authority and original namespace/generation/host/owner are
captured before Actor or pluggable router callbacks and before the original async
host control queue. Both invocation and causal cancellation stop a queued request.
No jobs_read/jobs_ack or producer payload permission is required. A Read-effect
context refuses. Replay authorizes its stored target under the current original
scope; static pre-effect failures with no target do not require fresh effect admission.

After async preparation, original Tool authority and Actor commit fences enclose
a nonblocking runtime-state guard and nonblocking original host transition guard.
These avoid the existing reverse authority lock order. Optional revision is checked
before the original nonrunning no-op. The original manager reserves public revision
and records cancellation intent; the matching runner token is selected from that
same verified namespace and signalled immediately after successful intent.

Cancel requests intent, not terminal settlement or output release. Legacy internal
cancel remains unchanged. Original Process stop/reap/drain and Job settlement own
completion; output remains retained with no delivered-prefix credit or ACK.

Failure after revision reservation is uncertain. Successful intent followed by
snapshot, receipt or provenance/budget failure remains factual committed completion.
Known compact completion/unchanged errors are retained Ready receipts and remain
replayable even if the original Job row has expired, with current original scope
and Control authorization. Ordinary receipts continue to resolve the stored target.
A faulty Actor gate after entry or an uncertain original transition retains Unknown.
Interrupted Control still uses original journaled host reconciliation, never an
automatic retry or a second outcome ledger.

The admitted public native consumer proves independent Cancel denial, retained
denial replay, fresh revision-checked intent, terminal observation through typed
Get, accepted replay despite later revision changes, and unchanged output ownership.
Exact source identities, commands and twenty-six focused tests are in TODO.
Generic invocation, callback lifetime and broader foundation gates remain open.

### Implemented typed finite Process input (`05ac5f3`)

`finite_job_send::{FiniteJobSend<'a>, FiniteJobInput<'a>}` exposes one borrowed
Text or EOF request through `JobRuntime::send_finite(&ToolContext, request)`.
Text is bounded to 64 KiB of UTF-8 bytes, including empty text; EOF is explicit.
The optional nonzero revision remains the original compare-and-act precondition.
Process roots select node 1; explicit interactive finite nodes retain their original
stdin endpoint; Graph roots refuse. Native Send represents mode=auto. Existing
Agent scheduling modes remain at the wire edge with their existing owner.

```rust
use aw_tools_adapter::finite_job_send::{FiniteJobInput, FiniteJobSend};

let receipt = runtime.send_finite(
    &tool_context,
    FiniteJobSend::new(reference, FiniteJobInput::Text("hello\n")),
).await?;
// Inspect receipt.is_error. EOF is a separate admitted invocation.
```

The original Control replay ledger retains Pending/Ready/Unknown and canonical
targets. Lookup precedes contextual resolution and effect admission. Native
fingerprints match the existing input/ref/rev field order; native None omits rev.
Wire omitted/null/explicit-auto mode and omitted/null revision identities remain
separate. Pending or Unknown never cause another write. No new input ledger,
scheduler, registry or outcome owner is introduced.

Exact independent jobs_send Control and non-model process.input capability snapshots,
original generation/host/namespace/execution owner and cancellation are captured
before router callbacks and async queue waits. Producer node runtime proof remains
preflight. Final handoff checks the exact original shell Tool publication alongside
jobs_send and process.input under one existing Tool authority read guard, then the
original Actor gate and nonblocking runtime/transition/input-registry locks. The
registry must still hold the captured Process endpoint. Both cancellation sources
are checked before revision reservation and input submission.

`aw-process::ProcessInput::prepare` reserves capacity in the existing bounded queue;
it submits no input. Dropping preparation releases capacity. Synchronous commit
uses that permit to send the original Write/Close command and response channel.
No authority/runtime guard crosses an await. The original async control queue
orders Send versus Cancel through the response wait. This fences handoff to the
original Process owner; it does not make asynchronous OS writes atomic or establish
a broader atomic shell-runtime proof.

The Process response remains authoritative. Receipt waiting prioritizes a completed
response, then observes original queue-owner loss. Interruption, timeout, closure or
I/O failure after handoff may follow partial writes and therefore remain uncertain
Transport/Unknown, including the original InputClosed error. A gate error after
handoff cannot discard an available factual Process response. Successful write/EOF
followed by missing status, provenance or budget failure stores a static committed
Ready result before returning Transport. These facts can replay after row expiry
under current original scope and authority; ordinary receipts resolve their target.
Interrupted Control still requires original journaled host reconciliation.

Input never grants output access, delivery credit, ACK or output release. The admitted
native consumer sends text once, replays it, closes stdin through a new invocation,
and observes exact retained byte count with jobs_read/jobs_ack absent. The latest
TODO records focused queue/regrant/replay/failure tests and strict feature checks.
Generic invocation, Hook/Context execution ports, callback expiry, causal limits,
selection/State/retirement and full HP-1–3/V1–V7 remain open.

### Implemented typed unified Job listing (uncommitted)

`jobs_list::JobsList<'a>` and `JobRuntime::list_jobs(&ToolContext, request)`
expose the existing metadata-only list of exposed Job roots, newest first.
The request contains only an optional borrowed opaque cursor and optional limit.
Cursor length is 1–512 bytes when present; limit is 1 through the configured host
ceiling, defaulting to the smaller of that ceiling and 20. The model-facing
jobs_list branch delegates to this same operation.

```rust
use aw_tools_adapter::jobs_list::JobsList;

let page = runtime.list_jobs(
    &tool_context,
    JobsList {
        cursor: previous_cursor.as_deref(),
        limit: Some(3),
    },
).await?;
// Status rows and any "more cursor=..." marker share the original result budget.
```

The original durable Store/router owns mixed Agent/finite exposure order and its
opaque cursors. The standalone finite path uses the existing ExposureIndex and
JobManager. Agent rows remain current projections from the captured original
router; finite rows retain original status and canonical provenance. The operation
creates no second index, status owner, replay ledger or authority registry.

One JobListRead captures the exact independent jobs_list Read binding and original
runtime generation, host, namespace and execution owner before router work. It
checks original ToolPolicy and Actor authority before and after each awaited list
or Agent-status observation and again before returning the completed projection.
Invocation and causal cancellation interrupt observation. Regrant cannot reopen
the captured grant or revive an old cursor. No authority/runtime guard crosses
an await. The original router remains captured for the whole call; its Store and
current ACL checks remain authoritative.

Listing needs neither jobs_get nor jobs_read, jobs_ack, jobs_cancel or producer
payload permission. It reads no payload, creates no delivered-prefix credit and
does not acknowledge, release or cancel retained work. A native Read error keeps
the original Agent's interrupted/no-output journal semantics; it is not a
fabricated successful error receipt.

Both paths use a cursor after each consumed root. The whole byte budget includes
every emitted row, finite provenance, separators and continuation marker. A row
that does not fit stays ahead of the returned cursor instead of being silently
skipped. Known retired/unavailable finite roots consume their original position;
unexpected owner/projection failures remain errors. With no consumed position,
an oversized first row returns Limit rather than a nonadvancing cursor. If earlier
unavailable positions were consumed, continuation may advance across those
positions while retaining the unrendered live row for the next page.

This preserves stable original ordering and current per-owner authorization; it
does not establish an atomic snapshot across all owners or one atomic ACL
publication boundary. Target-ref and query-scope selection, tree listing,
publication high-water snapshots, restore semantics and ancestor migration remain
open. Generic invocation, Hook/Context execution ports, callback expiry, root causal
limits, broader selection/State/retirement and full HP-1–3/V1–V7 remain open.

The latest [TODO checkpoint](TODO.md) records the admitted finite and actual
Store/router mixed consumers, focused paging/authority/retirement cases, corrected
fixture assumptions, executed validation versus retained evidence, and exact scope.
Typed Process input is signed in 05ac5f3; earlier signed finite operations remain
unchanged.

### Implemented original Hook continuation consumption (`dfa016a`)

`HostRuntime` remains the reservation owner. Resolving an Agent Hook takes its
one-shot sender but retains the original token, writer epoch, Turn and deadline.
The waiting dispatcher verifies that retained record against the current binding,
Envelope and exact active Turn before accepting the response. Its existing
reservation guard then abandons the record. Ready responses cannot cross original
Turn/deadline validity, and duplicate resolution cannot replace the first result.
Forged abandonment cannot remove another reservation.

Actor release checks these pending or resolved-but-unabandoned reservations in
addition to original input, deferred-message and active-Turn custody. Time expiry
and terminal Actor state do not establish physical receiver release. Existing
cancellation, error and timeout paths still drop the same guard; no second cleanup
owner, durable ledger or recovery replay is introduced.

`AgentSessionController::hook_custody()` exposes a read-only `runtime::HookCustody`
projection from the existing Runtime maps under the original lock. The controller
checks its current writer fence; Runtime checks original owner, full Actor
generation, Session binding and writer epoch. Terminal-but-retained Actors remain
inspectable. No tokens, callback data, serialized contract or wire method are added.

```rust
let custody = controller.hook_custody()?;
// HookCustody {
//     deferred_messages,
//     unresolved_agent_hooks,
//     resolved_agent_hooks,
// }
```

Unresolved reservations include running callbacks as well as parked Defer.
Resolved means the sender was consumed, including failed delivery, while its
original guard has not abandoned custody; it proves neither receiver acceptance
nor callback completion. Expired reservations remain visible until original
cleanup. Inspection consumes/expires nothing, and zero counts do not establish
that Turns, Jobs, state/checkpoints or native implementation users can retire.
Final release rechecks its original owners independently.

The trusted host-side `actor_owner::Service::resolve_hook(token, flow)` verifies
its original current SQLite writer and Runtime binding, then forwards to the
original `AgentSessionController`. It exposes neither that controller nor a new
Control/MCP operation. The receiver's final port verification independently keeps
the current-writer fence. Shared Actor-message HookPipeline version invalidation
is separate and unchanged.

A real native R1 Prompt can park before `TurnJournal::begin`; its claimed original
Input/accepted Queue entry, together with the original driver admission, still
blocks activation. Registering and preparing R2 does not approve that reservation
or replace R1's snapshot. Self-MCP activation refuses promptly without entering
the resolver. After authentic one-shot R1 completion and settlement, existing CAS
activation selects R2 for a later original Turn.

Idle retained captures have a different lifetime from admitted work. They keep
native code alive across replacement and rollback but their old binding generation
cannot authorize fresh execution. Tests observe collection only after the last
capture releases its native allocation. The whole prepared base/snapshot remains
conservatively retained, and existing registry root/snapshot/Arc/Weak withdrawal
checks are unchanged. This does not enable overlapping admitted executions or
qualify generalized component state/checkpoint retirement. The current driver
already borrows the original Agent through dispatch; final-verification hardening
is not a claim of a demonstrated driver Turn-substitution exploit.

### Implemented expected-binding activation

`aw-host/harness,service` exposes the shared typed request through the native
embedding boundary:

```rust
let request = aw_control::ActivateHarnessRequest {
    agent_ref: aw_control::AgentRef::new(agent_ref.clone())?,
    revision: candidate.revision.clone(),
    expected_binding: binding.binding_revision.into(),
    boundary: aw_control::HarnessActivationBoundary::NextTurn,
};
let receipt = service.harnesses().activate_native(
    &context, "activate:precise-v2", &request, &prepared, &mut agent,
)?;
```

| Type | Contract |
|---|---|
| `ActivateHarnessRequest` | Exact Agent/candidate, positive `expected_binding` and explicit `next_turn`; only already-adopted Agents in this native slice |
| `HarnessActivationReceipt` | Original `request_id` and exact resulting `HarnessBinding`; durable publication, not lasting readiness |
| `HarnessActivationBoundary` | Closed `next_turn` enum; unsupported boundaries/fields fail decoding |

A fresh semantic key advances the binding revision exactly once, including
explicit reselection of the same candidate. Rollback uses an older compatible
candidate, a new key and the current expected binding. Key replay returns the
original receipt even after subsequent activations; it never reinstalls a
historical binding. A reused key with different intent conflicts.

Store preparation returns either that original receipt or an opaque capability
with exact expected/next pins. Final commit rechecks current authority, writer,
lifecycle, binding CAS and original execution custody in one immediate
transaction. It publishes the binding, original audit and operation locator
together, using existing tables and clocks. A competing same-key commit returns
`Replayed`; the host drops its prepared installation. A fresh `Applied` result
installs synchronously while the same Agent remains exclusively borrowed.

This adapter changes ordered instructions and supported execution ceilings while
retaining installed strategy/route/toolset. Exact native preparation can replace
the selected Context root and schema-2 Hook suffix as described above. Every
unchanged reference retains its complete dependencies and actual selected handle;
remaining bindings stay exact. Both definitions require empty settings. Original
provider and base component custody stay retained beside current selected Hook
and Context custody. History, tools, grants, journal and execution identity retain
their original owners. Child/depth ceilings still require a compatible original
Actor Envelope at execution.

The eligible boundary excludes active/claimed/uncertain execution and original
workflow/retry work that still owns its previous selection. Pending unclaimed
Inputs have no execution custody and select when actually admitted. Historical
settled delegation metadata alone does not block activation. Resolving older
native closures alongside a newer default remains a separate capability.

Restart restoration derives the actual current binding generation, including
generations above one. It compares the complete returned pin before installing,
so an A → B → A race cannot relabel stale preparation. A crash after durable
publication leaves execution refused until that exact current native binding
is restored; there is no fallback to the previous composition.

Activation receipts are recoverable through the existing shared `operations.get`
as `OperationView::HarnessesActivate`, including attached Rust and MCP lookup.
`Harnesses::activate_installed(context, key, request, &mut agent)` shares the
same validation and commit path without requiring a second `PreparedHarness`:
initial trusted native adoption already retained the actual executable custody.
Installed-only activation requires unchanged definition schema, Context root,
ordered Hooks and complete graph. The generic `activate_native` entry checks its
supplied preparation and may perform the bounded Context/Hook replacement.
`activate_installed` and the shared installer capability require `aw-host/service`
alone. The `PreparedHarness`-based `bind_native` and `activate_native` methods
require both `harness` and `service`.

`aw_host::HarnessActivator` is the optional synchronous host capability:

```rust
pub trait HarnessActivator: Send + Sync {
    fn caller(&self) -> &PrincipalId;
    fn current_agent_ref(&self) -> &str;
    fn activate(
        &self,
        operation_key: &str,
        request: &aw_control::ActivateHarnessRequest,
    ) -> aw_agent_core::Result<aw_control::HarnessActivationReceipt>;
}
```

`Control::with_harness_activator` requires a persistent Store and matching bound
caller/origin. Only that configured Control advertises `harnesses.activate`.
The attached `StdioClient::harnesses_activate(operation_key, request)` and MCP
`aw_harnesses_activate` use the same closed request and publication receipt.
No code, replacement runtime or authority grant is accepted in the request.

`BoundAgentDriver::harness_activator()` returns a capability only when its actual
original Agent already has an installed native binding. This first driver adapter
serves that Agent only. The CLI MCP serving path attaches the capability when
present; an unadopted Agent does not advertise activation. Embedders may bind
the same driver capability to attached or MCP transports through Control.

The driver recovers original key replay before checking runtime availability.
Fresh activation requires idle original execution; it is rejected while a Turn
or other original-work constraint remains active, including a self-MCP call from
inside that Turn. `next_turn` therefore does not wait for a running Turn to end.
A bounded command is accepted under the same admission fence as Queue claims,
then processed on the original Agent before the next claim. Dropped reply
interest does not cancel entered work. Stop/close withdraw admission and settle
or reject waiting commands; transport loss requires original-key lookup rather
than automatic retry. Publication remains distinct from ongoing readiness.

Optional preparation/evidence/promotion fields remain target contracts and are
rejected by the implemented closed request.

### Resolved preparation and activation — target

The following resolved preparation, binding and activation lifecycle remains
foundation work. Its definition payload and prepare request use the implemented
schema above; the generic receipt/readiness response below remains a target,
while today's durable response is the compact publication receipt just specified.
Human aliases, if later supported by
authoring helpers, must resolve to exact refs before normalization.

HarnessRevisionRef identifies the immutable normalized composition and its
provenance. A reference is server-issued and opaque to external clients;
digest and dependency metadata are inspected through authorized operations.

Context and strategy slots use the shared exact ComponentRef with role checks.
A context owner resolves registered projection behavior; a strategy owner resolves
the original loop, a bounded pipeline, or a registered action/controller.
Neither is arbitrary embedded source code or a replacement TurnMachine.

PreparedHarness is native-only: retained exact implementation handles plus
validated metadata. Its pointers, closures and authority do not serialize.
The wire returns PreparationRef, revision, dependency summary, validation issues,
required capabilities and readiness. PreparationRef is an optional host-affine,
expiring acceleration hint, never authority or the durable revision identity.
An expired hint may be replaced by effect-free resolution of the same exact
revision from installed definitions. Missing code or required external startup
returns unavailable; never choose a different revision or silently run effects.
A durable revision remains inspectable independently.

**Current native profile:** `Harnesses::prepare_native(context, key, definition, installed)` uses one request admission and the original keyed Store prepare. It resolves the exact stored candidate and rechecks the original key and caller before returning `Preparation<T>`. `prepared()` borrows the optional native closure; `portable_receipt()` projects the same key, bound origin, original `HarnessPrepareReceipt`, and either `ready` or `unavailable` with canonical missing pins. The receipt’s `Applied` is the metadata publication, not activation. On replay the receipt is stable; readiness describes the supplied inventory now. No executable hint is issued. A later resolution error cannot erase the publication. V2 `harnesses.prepare` retains its metadata-only result.

The target spelling for the enriched operation was:

```rust
pub struct Preparation {
    pub summary: PreparationSummary,
    pub prepared: Option<PreparedHarness>,
}

impl Harnesses<'_> {
    pub async fn prepare(
        &self,
        caller: &CallContext,
        meta: RequestMeta,
        definition: HarnessDefinition,
    ) -> Result<OperationReceipt<Preparation>>;
}
```

PreparationSummary carries the immutable revision, optional preparation_ref,
validation/dependency summary and readiness. PreparedHarness exposes its exact
revision and summary and is not Serialize. The optional retained native closure
is present only when installed dependencies resolve without further effects.
The adapter projects the same receipt to OperationReceipt<PreparationSummary>,
preserving operation_ref, disposition and all factual metadata. No runtime
handles or authority serialize, and there is no second mandatory prepare call.
A lost runtime closure never erases the committed candidate's summary/result.

```json
{
  "v": 2,
  "id": "prepare-4",
  "method": "harnesses.prepare",
  "operation_key": "prepare-repo-helper-9",
  "params": {
    "definition": {
      "definition_schema": 1,
      "name": "repo-helper",
      "instructions": [
        "Preserve accepted decisions."
      ],
      "context": {
        "role": "context",
        "owner": "example.native",
        "id": "repo-focus",
        "revision": "context-v3",
        "contract_version": 1
      },
      "strategy": {
        "role": "strategy",
        "owner": "example.native",
        "id": "default-agent",
        "revision": "strategy-v1",
        "contract_version": 1
      },
      "route": {
        "role": "route",
        "owner": "example.native",
        "id": "review",
        "revision": "route-v5",
        "contract_version": 1
      },
      "toolset": {
        "role": "toolset",
        "owner": "example.native",
        "id": "workspace",
        "revision": "toolset-v2",
        "contract_version": 1
      },
      "limits": {
        "max_model_rounds": 8,
        "max_tool_calls": 16,
        "max_children": 0,
        "max_depth": 0,
        "max_output_bytes": 4096
      },
      "settings": {
        "concise": {
          "kind": "bool",
          "value": true
        }
      },
      "components": [
        {
          "component": {
            "role": "context",
            "owner": "example.native",
            "id": "repo-focus",
            "revision": "context-v3",
            "contract_version": 1
          },
          "dependencies": []
        },
        {
          "component": {
            "role": "strategy",
            "owner": "example.native",
            "id": "default-agent",
            "revision": "strategy-v1",
            "contract_version": 1
          },
          "dependencies": []
        },
        {
          "component": {
            "role": "route",
            "owner": "example.native",
            "id": "review",
            "revision": "route-v5",
            "contract_version": 1
          },
          "dependencies": []
        },
        {
          "component": {
            "role": "toolset",
            "owner": "example.native",
            "id": "workspace",
            "revision": "toolset-v2",
            "contract_version": 1
          },
          "dependencies": []
        }
      ]
    }
  }
}
```

prepare persists the candidate in the host-bound existing Project/owner scope
and checks disclosure/use of every referenced component through canonical owner
policy. Read/fork visibility is separate from target Agent activation rights;
there is no new harness ACL engine.

prepare validates metadata and records an immutable candidate through its
existing Store mutation boundary. It does not run child discovery, install
packages, probe a model or acquire source effects. Optional executable
realization uses the explicitly configured extension/process/provider owner,
such as extensions.reload; it is not a mandatory extra harness lifecycle.
The candidate may remain valid-but-unavailable until realization succeeds.

activate requires agent_ref, exact revision, expected_binding and next_turn.
Optional preparation_ref accelerates exact closure resolution; it cannot change
the selected revision or any authorization check. Optional evidence_ref is
checked against independently configured promotion
policy; possession of a report ID is not permission. The authenticated caller,
target, candidate/baseline, expected binding, evaluator/policy revision and
evidence validity are rechecked at the binding commit.

HP-3 implements baseline current-authority/CAS activation and the typed eligibility
integration boundary. HP-7/8 supply optional report and promotion-policy behavior.
If the request or configured policy requires an absent validator, refuse with
unsupported (or unavailable for a configured but unusable dependency) before
commit. Never ignore evidence_ref or a policy requirement because its engine is
not installed. Baseline activation under a policy that requires no experiment
remains usable without those components.

Desired binding is durable. Applied/effective revision is recorded per admitted
Turn or pinned pipeline run. Admission rereads/rechecks the binding in the
original writer/admission transaction while retaining the prepared dependency
custody. A stale effect-free preparation may restart; an effect may not.

Same-name tool replacement cannot rely on retained Arc handles alone:
ToolBindingAuthority checks the exact live registration. Initial activation
defers per-Agent tool rebinding until every affected Turn, Job and parked
continuation releases its exact binding custody. Coexisting versions need
distinct still-live registration identities within the original authority.
Current revocation remains effective against both.

Rollback is activate of an older compatible revision using a new semantic key
and current expected_binding. It changes future selection only.

### New harness request/result contracts

| Method | Required request / optional fields | Result and mutation behavior |
|---|---|---|
| harnesses.list — implemented | optional scope_agent_ref (default: bound Agent), optional after, limit 1–128 | HarnessPage: selected scope, caller-owned `{ revision, digest }` rows in ascending digest order, `next_after` or null; no readiness or binding claim |
| harnesses.get — implemented | revision | HarnessRevision with immutable normalized definition, digest and original scope; authorized read |
| harnesses.fork — implemented | revision; optional proposed_name | ForkHarnessResult with revision and editable definition; authorized read, no persistent draft owner |
| harnesses.prepare — implemented metadata | definition; operation_key in envelope | HarnessPrepareReceipt; sole candidate-creation mutation. Native resolved Preparation and generic receipt projection above remain a target |
| harnesses.diff — implemented | before, after exact revision refs | DiffHarnessResult with endpoints and bounded semantic field/settings/component difference; read |
| harnesses.for_turn — implemented | execution_ref | TurnHarnessLookup with original admitted binding or explicit null |
| harnesses.binding — implemented selection | agent_ref | HarnessBindingLookup with exact selection or explicit null; active-execution/readiness projection remains a target |
| Native activate_native / activate_installed — implemented | ActivateHarnessRequest, semantic key and exclusive original Agent; activate_native also checks PreparedHarness | HarnessActivationReceipt; compatible instructions/limits and explicitly prepared selected Hooks, keyed expected-binding CAS and exact native installation; installed-only path requires unchanged schema/order/graph |
| harnesses.activate — implemented when configured | agent_ref, revision, expected_binding, boundary; operation_key in envelope | HarnessActivationReceipt through the original adopted Agent driver; idle execution required, optional capability discovery, original-key recovery |

There is no additional define/save-draft operation: authors edit returned values locally,
then prepare an immutable candidate. Validation failures create no active
binding; candidate metadata is retained only through the original candidate
mutation contract. The plural harnesses facet is canonical across adapters.

## 7. Method inventory

Names below are target v2 names. Their request/result schemas and owner mappings
are foundation deliverables; implementation capabilities may arrive independently.
Existing v1 methods remain compatibility adapters until their removal is separately
authorized and verified.

| Facet | Proposed methods | Existing authority |
|---|---|---|
| Discovery | system.describe | Configured host capabilities |
| Agents | agents.list/get/create/edit/admission/access.list/access.set/send/close | Store Agent state, ACL, original Input/creator/close composition |
| Inputs | inputs.list/read/add/edit/delete/send | Existing staged-input owner and actual Input admission |
| Jobs | jobs.list/get/read/send/ack/cancel | Original Agent router / JobManager / Process owner |
| Harnesses | harnesses.list/get/fork/prepare/diff/binding/activate | Composition records plus existing Agent admission |
| Extensions, qualified | extensions.list/get/reload/withdraw | Host-configured Process Extension and original registry/process owners |
| Observation | observations.read/watch | Authorized projections and original Store/Job observation |
| Events | events.read/subscribe/publish | Existing Event/Input/subscription owners |
| Context | context.inspect/prepare/apply | Existing ContextFlow and disclosure/provenance owners |
| Environments | sandboxes.list/get; checkpoints.get/create/restore | Only qualified existing resource constructors |
| Experiments | experiments.compare/list/get/report/cancel | Ordinary Agents/Jobs/pipelines and immutable experiment facts |
| Operations | operations.get | Read projection of original owner custody |
| Inference, optional | inference.capabilities/resolve | Configured Provider/executor selection; no execution |

This does not expand the compact ordinary model-facing tool vocabulary.
MCP export profiles expose selected typed tools; internal facet completeness
does not imply every operation is model-granted.

Agent creation chooses an authorized exact HarnessRevisionRef and configured
environment reference. Trusted provider/site/Sandbox construction context stays
outside caller parameters. Existing canonical execution references are retained.

extensions.reload/withdraw accept an already configured extension_ref and
expected_revision under their semantic operation key. Reload stages the selected
implementation through the original Process owner and publishes only validated
definitions; it is not an arbitrary executable/path upload API. Withdrawal
preserves live users and retained recovery dependencies or returns conflict.
Native privileged registry maintenance retains its separate quiescent boundary.

agents.send accepts agent_ref and text under one operation_key and returns
OperationReceipt<InputSubmission>. The SDK convenience agent.send maps directly
to this original Input submission owner, never a hidden inputs.add then
inputs.send sequence. Its domain payload identifies the original input and
current acceptance/queue state; execution_ref remains absent until the original
owner has actually allocated/admitted the corresponding execution. Inspect the
original operation or observe changes to obtain that reference. inputs.send
retains its distinct existing role of sending explicitly staged drafts.

No universal jobs.start bypass: an Agent turn starts through Input admission,
a pipeline through its owner, and finite tool work through original tool/Graph
admission. jobs.send keeps the existing directed-input/stdin semantics.

experiments.compare returns OperationReceipt<ExperimentStart>. Its value
contains experiment_ref; the standard receipt execution_ref is optional and
appears only when original execution custody exists. Acceptance does not imply
completion. experiments.get/report inspect the factual experiment state and
report, which binds exact baseline/candidate, initial state/environment selection,
evaluator and results. Promotion uses harnesses.activate; there is no separate
promotion scheduler or mutable success ledger.

## 8. Observation and cancellation

### Implemented current-state observation

`observations.read` and `observations.watch` observe a fully canonical Agent
root or exact Turn. They share the existing Agent and Turn projections with
`agents.get` and `jobs.get`; a missing exact Turn remains an explicit null
observation. Finite Jobs, Event streams and broad selectors remain separate
owner-specific work.

| Surface | API |
|---|---|
| Native | `Service::observations().read(context, canonical_ref, after)` |
| Native wait | `Service::observations().watch(context, canonical_ref, after, wait_ms).await` |
| Shared control | `Call::ObservationsRead(ReadObservationRequest)`; `Call::ObservationsWatch(WatchObservationRequest)` |
| Async dispatch | `Control::dispatch_async(request).await`; synchronous dispatch supports reads and explicitly rejects waits |
| Attached Rust | `StdioClient::observations_read(request).await`; `observations_watch(request).await` |
| MCP | `aw_observations_read`; `aw_observations_watch` |

Read arguments:

```json
{
  "target": "/d:local/i:alice/p:repo/a:root/t:1"
}
```

Omit `after` to establish a baseline. Later reads add the exact opaque `after`
cursor returned by that baseline. Watch requires `target`, `after` and
`wait_ms` in 0..30000; it uses the same result:

- `{"status":"snapshot","cursor":"...","value":{"kind":"turn","value":{...}}}`:
  the current public projection, with `kind` equal to `agent` or `turn`.
- `{"status":"unchanged","cursor":"..."}`: the same observed state; after a
  wait, no difference was visible at its final read.
- `{"status":"stale"}`: the cursor belongs to a different authorization,
  Store/restore, target or disclosure scope. Request a fresh baseline deliberately.

These are repeatable snapshot validators, not consuming Event positions. Reusing
an older cursor returns the current difference again; a lost reply cannot advance
server-side progress. Multiple intermediate changes may coalesce, and no ordered
change history or gap-free stream is claimed.

The original Store reads the projection and its scope in one transaction.
Each read reauthorizes the bound origin, target and original context sources
before comparing the cursor. A cursor grants no authority. Scope binds Store
identity/restore generation, caller, target, origin, access generations and source
disclosure. Revoke/regrant may stale a cursor even when visible state is unchanged.

Watching subscribes to the existing Store wake hint before its first read,
releases the transaction before waiting, and performs a final durable read at
the deadline. Missing/external-process hints can delay a change until that read.
There is no polling loop, cursor ledger, event bus or new execution owner.

Dropping a native wait, cancelling an MCP request or disconnecting MCP detaches
observation only. MCP admits at most eight concurrent watches while preserving
the existing 16-request transport bound. Attached stdio stays ordered with one
call in flight; use a separate control connection for cancellation during a
watch. The SDK adds the requested wait to its normal transport timeout.

### Owner-specific event and page contracts

Future owner-specific page selectors require explicit typed variants and
capabilities; they must preserve the Agent/Turn snapshot semantics above.
A page returns an opaque continuation cursor, with explicit timeout, stale,
lagged and unavailable outcomes where those concepts apply to that owner.
Adding a page projection does not create another Event bus.

Cursors bind caller authorization generation, Store identity/restore generation,
selector, placement/projection generation and progress as required by their
original owner. Cursors carry no authority and do not create cross-Store order.
Revoke/regrant may stale a cursor even if the visible Agent revision is unchanged.

A lagged cursor reports the authorized resnapshot/rebaseline action; never
silently skip retained work or claim a gap-free stream after retention loss.
Finite Job byte offsets remain byte offsets, not Store positions.

Dropping/cancelling a watch detaches observation only. Cancelling execution
requires jobs.cancel, agents.close or the original operation-specific control.
A cancellation request is not a terminal fact. Preserve actual settlement,
partial output and unknown external effects.

Durable events.subscribe is distinct from ephemeral observation watching:
it uses the original subscription activation/generation and Input delivery
owner. A transport disconnect cannot silently delete durable subscriptions.

## 9. MCP adapter and version matrix

### Implemented local tools adapter

The optional `aw-mcp/server` feature exposes
`ControlServer::new(Arc<aw_host::Control<R>>) -> Result<ControlServer<R>>`,
`ControlServer::serve(reader, writer).await`, and
`aw_mcp::server::serve_stdio(control).await`. It uses the existing trusted
caller/origin binding and rechecks current Store authority through Control on
every call. Construction verifies discovery and starts no Agent or transport.
The root `mcp-server` feature is included in the full product build; the crate's
server feature remains opt-in.

The actual CLI is:

```sh
aw mcp serve --stdio --mcp-profile authoring
```

It accepts the existing provider and local target options, requires durable
SQLite state, reserves stdout for MCP and leaves diagnostics on stderr. It is
separate from MCP-client inspection and `aw.rpc`; ordinary startup opens no
MCP server. The authoring profile currently exposes only the implemented
control subset.

The fixed catalog is selected from `Method::ALL` and discovery capabilities:
`aw_system_describe`, `aw_agents_get`, `aw_agents_list`,
`aw_agents_create`, `aw_agents_close`, `aw_agents_edit`, `aw_agents_admission`,
`aw_agents_access_list`, `aw_agents_access_set`, `aw_agents_send`,
`aw_inputs_list`, `aw_inputs_read`, `aw_inputs_add`, `aw_inputs_edit`,
`aw_inputs_delete`, `aw_inputs_send`, `aw_jobs_get`, `aw_jobs_cancel`, `aw_operations_get`,
`aw_observations_read`, `aw_observations_watch`, `aw_harnesses_prepare`,
`aw_harnesses_list`, `aw_harnesses_get`, `aw_harnesses_fork`, `aw_harnesses_diff`,
`aw_harnesses_binding`, `aw_harnesses_for_turn` and `aw_harnesses_activate`.
Persistent hosts expose the durable candidate and binding methods. Creation,
close and activation are advertised only when the bound Control has the
corresponding trusted capability.

MCP owns the JSON-RPC envelope. Tool arguments are the original flat typed
parameters, with a required `operation_key` for create/direct send/cancel and
staged Input writes. These keyed methods extract the key into AW's operation envelope;
`operations.get` retains its lookup key inside its parameters. Reads and CAS
writes reject unsupported fields; state writes require `expected_revision`.
Explicit `permissions: null` revokes access; omission is malformed.

`aw-control/schema` adds optional schemars-based JSON Schema 2020-12 generation
to the existing request DTOs. `Method::params_schema()` and
`OperationKey::schema()` supply discovery; `Call::decode_params()` and
`Request::new()` supply the original decoding and semantic validation.
Default aw-control stays dependency-free and wire-only retains serde/serde_json.
Schemas describe closed objects, string counters, references, nullable fields
and portable bounds. Typed validation owns exact UTF-8 byte limits, u64 overflow
and cross-field rules. MCP defines no duplicate request model.

Success returns the complete original method value in `structuredContent`,
without an extra AW response envelope. Text-capable clients also receive a
complete JSON copy when it fits. If that copy would exceed the result budget,
a short text notice replaces the copy while preserving complete structured
facts. If the structured result itself cannot fit, return a bounded
`LimitExceeded` error with the factual effect state; never truncate a receipt
or answer into a false complete result. Application errors are typed tool
results with `isError`, stable AW error codes and effect state.

| Boundary | Implemented limit or behavior |
|---|---|
| Protocols | Official rmcp 3.5.0, MCP 2026-07-28 and 2025-11-25; tools capability only |
| Input frame | 200 KiB: 192 KiB control budget plus 8 KiB MCP routing allowance |
| Original control request | 192 KiB, with existing method-specific bounds |
| Tool result | 128 KiB serialized complete result; catalog also bounded |
| Native dispatches | At most 16 concurrent entered Control calls |
| Transport request IDs | At most 16 outstanding, including abandoned IDs; retain normal replies until flush and pre-write cancellations as tombstones until disconnect |

Cancellation before response writing suppresses the unstarted reply and retains
a bounded ID tombstone for the connection, preventing a late response from
colliding with a reused ID. A response already being written retains its ID
until flush. Duplicate live IDs or a full 16-ID window close the connection;
reconnect and retain original operation keys when inspecting accepted work.
Cancellation does not release tombstone capacity or cancel native work.

EOF ends response delivery and drains entered synchronous calls and owned
async close tasks. Watches detach. MCP request cancellation does not mean AW
execution cancellation; explicit `aw_jobs_cancel` reaches the original Turn
owner and `aw_agents_close` reaches the original Agent lifecycle owner. A lost reply requires original
operation lookup for keyed mutations, or current-state inspection before
deliberately choosing a new CAS write.

### Implemented bound root Queue driver

`HostAgentClose::start_driver(Agent, ProviderSelection) -> Result<BoundAgentDriver>`
moves the already-built, journaled Agent into its original owner's worker.
It verifies that exact binding and attaches a wake to the existing owner;
another owner or an existing driver is rejected. The original tools, provider
selection, authority and journal remain in use. Owner identity is the shared
state Arc, not matching field values or a new generated identity.

Startup attaches without an automatic wake or new Turn claim. Reconciliation
of retained legacy event inputs does not signal execution. A fresh send or an
explicit native Router wake signals the bound route. Same-key send replay
returns the original receipt before live routing and never wakes the driver;
startup, lookup and replay do not resume retained Pending input.

Root and newly activated child drivers share the original worker body; a
coalesced one-slot wake hints that it should drain eligible Queue input, not
that exactly one input exists. A fresh send can therefore wake the driver to
drain both earlier retained Pending input and the new input. Queue admission,
settlement and observational replay remain with their original owners.

For a private child, the local Linux owner can separately advertise
`control-child-resume`. The application selects the original parent, creation
key and send key in a read-only attachment. A subsequent `agents.send` with
the saved request explicitly asks the live worker to claim that original Input.
Normal mailbox ordering, current Submit authority and the original encrypted
payload apply at claim. The original send receipt tracks execution.
[Local protocol](../../docs/LOCAL-PROTOCOL.md#send-another-input-to-a-private-child)

After the MCP transport drains entered Control calls, the CLI invokes
`BoundAgentDriver::shutdown(self) -> Result<()>`: stop new Queue claims, finish
the already-admitted Turn without implicit cancellation, join the worker, and
conditionally withdraw only this original owner. Remaining Pending entries
remain durable. Driver stop does not perform Agent close; an open Agent stays
open. An explicit Agent close retains its separate cancellation and lifecycle
semantics. Dropping a driver requests stop without joining.

The generic `ControlServer` remains an adapter; an embedding owns its driver
and shutdown ordering. The CLI joins its root driver only. Task-bearing
children retain their original detached workers; this is not a promise that
all children are joined on root connection shutdown.

No HTTP server, Tasks, resources or prompts are advertised. Durable candidate
authoring and configured compatible activation use the shared methods documented
in §6. Real MCP SDK integration has exercised both supported protocol versions
through the original Control fixture. See
[aw-mcp usage](../../../crates/aw-mcp/README.md).

### Target evolution beyond the implemented subset

MCP uses its own JSON-RPC envelope. Map a selected tool's typed arguments to
the same service method; do not nest an aw.rpc envelope inside every tool.
Future resource reads and task/control requests get fresh authenticated
CallContext.

| Wire profile | Adapter obligation |
|---|---|
| MCP 2026-07-28 | Stateless core; per-request version/capabilities; version-correct result types |
| 2026 Tasks extension | io.modelcontextprotocol/tasks; server-directed task creation after client support |
| Earlier supported MCP | Explicit version decoder/encoder and capability matrix; no mixed task/session assumptions |
| No Tasks capability | Return a normal bounded submission receipt where the tool contract permits, or a version-correct capability refusal |

The 2026 Tasks extension supports tools/call through tasks/get, tasks/update
and tasks/cancel. Publish a task handle only after its durable lookup is
available. AW task mapping references original operation custody; it does not
invent another execution state machine. Task cancellation routes to the
original AW cancellation owner; uncertain underlying effects stay explicit.
Input responses route to the actual pending owner-bound request.

Application refusal is an appropriate typed tool error/result; malformed
protocol uses the selected MCP version's protocol errors. Do not allocate AW
codes in MCP-reserved ranges. Preserve complete structured results and bounded
human-readable summaries without serializing secrets.

An MCP task ID is neither a capability nor an idempotency key. Authentication
and current object authorization apply on every get/update/cancel. Task result
retention may expire independently of original replay tombstones; expiry does
not make an earlier effect executable again.

HP-3's implemented stdio/local adapter above provides the shared control subset.
The full programming surface and remaining foundation contracts are still
targets. Shared schema/result/error/authorization mapping must remain aligned
as each family becomes executable. HP-4 adds optional profiles, richer client
ergonomics, negotiated Tasks support and remote adapters over those contracts.
Remote HTTP export requires verified principal mapping; same-UID socket trust
is not Internet authentication. Ordinary aw startup opens no server.

Primary protocol sources, checked 2026-11-28:
[2026 base](https://modelcontextprotocol.io/specification/2026-07-28/basic),
[release](https://blog.modelcontextprotocol.io/posts/2026-07-28/),
[Tasks](https://tasks.extensions.modelcontextprotocol.io/specification/2026-07-28/tasks).
Protocol-specific tests must use the pinned official schema selected by the
implementation, not assumptions about the currently installed MCP SDK.

## 10. Process Extension successor protocol

The dependency-light [`aw_control::process_extension`](../../../crates/aw-control/src/process_extension.rs) defines the ABI-3 manifest, host and child request frames, correlated success/error replies, and bounded scoped ports. The separate `aw-extensions` host executes **ABI 2 only**. Omit `--extension-abi` or select `2` for the existing host; an unsupported explicit version refuses before checking or launching the executable. A valid ABI-3 frame is not a dispatch, registry publication or port grant. HP-6 still owns the full-duplex dispatcher, schema compilation against the exact installed contribution, callback scope expiry, and live process recovery.

Current aw-extensions ABI is 2. Do not silently extend its strict response or
manifest grammar and call that compatible. Target a separately selected
successor ABI (proposed 3); keep an ABI-2 adapter for existing tools/hooks/prompts.
Host configuration selects the ABI before launching; no effectful version probes.
Its complete declared manifest/callback/ctx schemas, scope and lifecycle rules
are foundation contracts. HP-6 implements and qualifies the expanded process
dispatcher and language SDK against them; HP-3 does not advertise that dynamic
support merely because the codec types exist.

Preserve bounded one-JSON-message-per-line framing and the existing
v/id/method/params request and v/id/ok/result response model. Add explicit typed
error and invocation fields only in the successor version. Use disjoint host
and child request-ID namespaces.

```json
{
  "v": 3,
  "id": "h:41",
  "method": "invoke",
  "params": {
    "definition": {"owner":"repo-tools","role":"action","id":"review","revision":"3","contract_version":1},
    "invocation": "opaque-host-scope-7",
    "budget": { "remaining_ms": 12000, "nested_calls": 256, "depth": 0 },
    "input": { "change_ref": "artifact:change-9" }
  }
}
```

```json
{
  "v": 3,
  "id": "c:8",
  "method": "ctx.state.get",
  "params": {
    "invocation": "opaque-host-scope-7",
    "key": "review-preferences"
  }
}
```

The host scope table binds connection generation, selected Extension,
Agent/Turn, exact contribution, permitted ports and budget. The child cannot
supply replacement identities or extend the scope's lifetime.
Host monotonic deadlines govern; reported remaining_ms is advisory to the child.

At most one top-level callback runs per process connection. During it, nested
ctx calls may occur under its scope: at most 8 cross-extension callback levels
and 256 nested calls per root deadline. Synchronous re-entry into the same
process is rejected before dispatch. Unsolicited or expired-scope calls fail.

Keep frame 256 KiB and manifest 128 KiB ceilings plus native role-specific
bounds. HP-1/2 establish count, size and recursion limits for every declared
manifest/callback family in its schema/capability contract; HP-6 implements and
qualifies enforcement. Do not defer these wire boundaries to feature promotion
or assume current 32-tool/3-hook limits describe the whole expanded registry.

describe is executable work under explicitly selected process custody.
A manifest names the host-selected Extension exactly, declares schema/code
metadata and registers definitions atomically. It never grants activation.

Cancellation or malformed/mismatched/incomplete responses poison the connection,
expire invocation scopes, suspend affected handlers and retain uncertain effect
custody. Process cleanup uses aw-process; it cannot report proven termination
without facts. Restart performs fresh describe/validation/publication and does
not replay an uncertain callback.

Hook Defer uses the existing continuation owner and bounded deferral contract.
A process-generated string cannot reconstruct a parked continuation after
process loss. Unsupported durable continuation recovery returns unavailable.

Initial dynamic contributions: tools, safe Agent hooks, actions, resources,
views, event types/handlers, semantic UI, settings and typed State.
Provider/ProviderHook/ProcessHook/Compactor/SourceDriver/SandboxDriver/
VaultProvider/TrustPolicy stay native-only. A separate process is not isolation;
untrusted executable authoring needs a qualified executor, not a manifest claim.

## 11. Source anchors and verification

- [Current IPC](../../../crates/aw-client/src/protocol.rs) and
  [client uncertainty](../../../crates/aw-client/src/lib.rs).
- [Headless v1](../../../src/headless.rs).
- [Process Extension ABI 2](../../../crates/aw-extensions/src/lib.rs).
- [Tool binding authority](../../../crates/aw-agent-core/src/tool.rs).
- [R6 dynamic contract](../dl200-unified-jobs-agent-events-2026-11-20/SPEC.md),
  especially the Process Extensions section.

This document distinguishes implemented protocol subsets from target contracts.
HP-1–3 must qualify the complete shared contracts and real baseline SDK/MCP path. Each later component qualifies only
its added capability and affected boundaries. Reuse the selected V1/V2/V7
foundation scenarios and one real native composition example; compile/schema
checks support them rather than becoming a new fixture or evidence matrix.
Documentation checks do not qualify runtime behavior.
