# aw-mcp

MCP adapters for AW. The default crate consumes external MCP servers over stdio
and Streamable HTTP. The optional `server` feature exposes an existing,
authenticated AW control service to an MCP client over an explicit local
connection. Both paths reuse the original tool and execution owners.

## Serve AW over stdio

With the root product's `mcp-server` feature enabled (included in `full`):

```sh
aw mcp serve --stdio --mcp-profile authoring
```

The command accepts AW's existing provider and local target options and requires
durable SQLite state. `--stdio` is explicit; `authoring` is the current default
profile. Stdout carries MCP messages and diagnostics use stderr. Existing
MCP-client inspection commands remain separate.

The CLI moves its already-built, journaled root Agent into a bound Queue driver.
It retains the original owner, tools, journal and provider selection. Startup
attaches the driver without an automatic wake. A fresh send or explicit native
Router wake signals it through the existing owner route. A same-key send replay
only returns the original receipt and never wakes the driver. Startup, lookup
and replay do not resume retained Pending work.

The current authoring profile exposes Agent control, observation and durable
harness candidate authoring. Candidates can be prepared, inspected, forked and
compared while the host runs. Hosts can explicitly adopt a frozen native candidate and expose its binding.
A host with an adopted Agent and bound native activator can also offer live replacement.
Remote HTTP serving, Tasks, resources and prompts are outside this profile.

## Embed the server

Enable `aw-mcp`'s `server` feature and pass the bound control service supplied by
your host:

```rust
use std::sync::Arc;
use aw_host::{
    service::{AgentExecutionOwner, InputRuntime},
    Control,
};

async fn serve<R>(control: Arc<Control<R>>) -> aw_agent_core::Result<()>
where
    R: InputRuntime + Send + Sync + 'static + ?Sized,
    R::Owner: AgentExecutionOwner,
{
    aw_mcp::server::serve_stdio(control).await
}
```

For supplied asynchronous streams, use
`ControlServer::new(control)?.serve(reader, writer).await`. The reader and
writer implement Tokio's `AsyncRead` / `AsyncWrite`, respectively, plus
`Send + Unpin + 'static`.

Construction checks discovery and opens no transport or Agent. The adapter uses
the Control's trusted caller and Agent origin. Every operation passes through
current Store authorization. A request cannot replace its caller, origin,
execution binding or provider identity.

An embedding owns its Agent driver and shutdown separately from the generic
ControlServer. For the existing root lifecycle owner,
`HostAgentClose::start_driver(agent, selection)` consumes the original Agent and
returns a `BoundAgentDriver`; `BoundAgentDriver::shutdown(self)` stops new Queue
claims and joins its worker after the admitted Turn finishes. If the Store has a
selected native harness, restore that exact binding before starting the driver.
Starting from the journal alone returns `Unavailable` without attaching a wake
or claiming pending input. Starting another driver for the same live owner is
rejected. Shutdown is blocking: async hosts must run the join on a blocking lane
while continuing to poll attached transport tasks. The CLI reuses its existing Tokio runtime for that lifetime. Dropping the
driver requests stop but does not join it.

## Tools and arguments

Discovery selects the supported methods from the shared typed catalog. Creation
and close appear only when the host supplies the corresponding trusted capability.
Harness discovery and authoring require a persistent Store.

| MCP tool | AW method | Write identity |
|---|---|---|
| `aw_system_describe` | `system.describe` | Read |
| `aw_agents_get` | `agents.get` | Read |
| `aw_agents_list` | `agents.list` | Read |
| `aw_agents_create` | `agents.create` | Required operation key |
| `aw_agents_close` | `agents.close` | Required expected revision |
| `aw_agents_edit` | `agents.edit` | Required expected revision |
| `aw_agents_admission` | `agents.admission` | Required expected revision |
| `aw_agents_access_list` | `agents.access.list` | Read |
| `aw_agents_access_set` | `agents.access.set` | Required expected revision |
| `aw_agents_send` | `agents.send` | Required operation key |
| `aw_inputs_list` | `inputs.list` | Bounded plan metadata |
| `aw_inputs_read` | `inputs.read` | Text chunk at expected plan revision |
| `aw_inputs_add` | `inputs.add` | Operation key and expected plan revision |
| `aw_inputs_edit` | `inputs.edit` | Operation key and expected plan revision |
| `aw_inputs_delete` | `inputs.delete` | Operation key and expected plan revision |
| `aw_inputs_send` | `inputs.send` | Operation key and expected plan revision |
| `aw_harnesses_prepare` | `harnesses.prepare` | Required operation key |
| `aw_harnesses_list` | `harnesses.list` | Read a page of private candidate metadata |
| `aw_harnesses_get` | `harnesses.get` | Read immutable candidate |
| `aw_harnesses_fork` | `harnesses.fork` | Read editable definition value |
| `aw_harnesses_diff` | `harnesses.diff` | Read semantic difference |
| `aw_harnesses_binding` | `harnesses.binding` | Read exact Agent selection or explicit null |
| `aw_harnesses_for_turn` | `harnesses.for_turn` | Read the binding recorded at admission for an exact local Turn |
| `aw_harnesses_activate` | `harnesses.activate` | Operation key and expected binding; requires a bound activator |
| `aw_jobs_get` | `jobs.get` | Read |
| `aw_jobs_cancel` | `jobs.cancel` | Required operation key |
| `aw_operations_get` | `operations.get` | Lookup by original operation key |
| `aw_observations_read` | `observations.read` | Repeatable snapshot |
| `aw_observations_watch` | `observations.watch` | Bounded observation wait |

Tool arguments are flat original method parameters. For example, the arguments
to `aw_agents_send` are:

```json
{
  "agent_ref": "/d:local/i:alice/p:repo/a:root",
  "text": "Review the current change.",
  "operation_key": "review-change-1"
}
```

Create/direct send/cancel, candidate prepare and all staged Input writes extract `operation_key`
into the AW mutation envelope.
The arguments to `aw_operations_get` are
`{"operation_key":"review-change-1"}`; its key stays in the original lookup
parameters. MCP JSON-RPC IDs correlate responses and are independent of these
stable operation keys.

Agent CAS state writes require decimal-string `expected_revision` and reject
an operation key. For access revocation, provide explicit `"permissions": null`;
omitting permissions is malformed. References must be fully canonical.
Unknown authority fields are rejected.

Input schemas come from the existing `aw-control` DTOs through its optional
`schema` feature. The adapter uses `Method::params_schema()`,
`OperationKey::schema()`, `Call::decode_params()` and `Request::new()`.
There is one request model shared by native control, the attached SDK and MCP.
Typed validation remains authoritative for UTF-8 byte limits, integer overflow
and relationships between fields.

## Compose staged Inputs

`aw_inputs_list` returns the complete bounded plan order and intent: at most
256 Input IDs, with its own revision. Text bodies are omitted and no vault
access is needed. `aw_inputs_read` takes Agent, Input ID, expected plan revision,
byte offset and a 4–16384-byte limit. It returns a UTF-8 chunk and explicit
`next_offset`, or null at EOF. A changed revision conflicts; missing encrypted
custody fails without creating a replacement key.

`aw_inputs_add/edit/delete/send` require an operation key and the observed
**Input-plan revision**, independently of the Agent state revision. Add stages
ordered text/intent items; edit changes one item; delete selects distinct IDs;
Send selects IDs or all staged Inputs. Existing contribution/control, submit
and cross-author management permissions still apply.

Writes return compact original mutation receipts. Applied replay returns that
same receipt even after the plan changes. `aw_operations_get` exposes Prepared,
Applied, Rejected or Unknown original custody. An uncertain control is inspected
before any further action. Same-key Send replay never resolves or wakes a live
runtime; accepted publication does not establish Turn completion.

## Compose durable harness candidates

`aw_harnesses_prepare` accepts a bounded `definition` and an `operation_key`.
It returns the original `request_id`, opaque `revision`, canonical `digest`
and `scope_agent_ref`. The definition uses exact component references, ordered
instructions, typed settings and existing Budget limits. Schema and semantic
validation are shared with native Rust. Publication stores metadata; it does
not resolve code or activate an Agent.

`aw_harnesses_list` with `{"limit": 16}` lists the caller's private candidates
for the bound Agent, including inactive revisions. Optionally select one authorized
`scope_agent_ref` in the same Project. Each entry contains only `revision` and
`digest`. To continue, pass `next_after` as `after` with the same scope; null
means no more candidates. The page limit is 1–128.

`aw_harnesses_get` reads an immutable revision. `aw_harnesses_fork` accepts
a revision and optional `proposed_name`, returning a local editable definition
without creating a draft. `aw_harnesses_diff` compares exact `before` and
`after` revisions and returns changed fields, setting keys and components.

Candidates are private to their stable owner in the verified Project. Current
Project membership and access to both the bound Agent and original Agent are
checked on every request. Fresh prepare additionally requires contribution
authority. Private definitions use existing encrypted vault custody. Same-key
prepare replay and `aw_operations_get` recover the original compact receipt
without running code or requiring payload decryption.

Definitions are bounded at 128 KiB. The same MCP result budget includes response
overhead, so a near-ceiling get/fork may return LimitExceeded; use the original
control/attached SDK path for complete inspection. Results are never truncated.
Reopening restores durable metadata without starting execution. If a host has
explicitly adopted a candidate, its exact native preparation must be restored
before further Turns.

`aw_harnesses_binding` accepts `agent_ref` and returns that Agent plus a required
`binding` field: null for unbound Agents, otherwise the exact Agent, candidate
revision, digest and positive decimal-string binding revision. Current candidate
privacy and Agent access apply. This is a selection read; it neither activates
code nor asserts executable readiness. For historical inspection, pass an exact
`execution_ref` to `aw_harnesses_for_turn`. Its required `binding` field is null
if no selection was recorded, never a fallback to the Agent’s current binding.
Initial adoption belongs to the native host through `Service::harnesses().bind_native`.

## Close through the original lifecycle owner

Bind an existing `AgentCloseRuntime` with `Control::with_closer(Arc<C>)`.
Its trusted caller and current Agent must match the Control. The durable CLI
already binds its original `HostAgentClose`.

`aw_agents_close` accepts `agent_ref` and a positive decimal-string
`expected_revision`. It returns the current authorized Agent view in
`closing` or `closed`. Current-Agent close waits for the original Turn and
finite work to settle and retires pending input; routed close can return
`closing` while its original controller finishes. Use `aw_agents_get` or
observation read/watch to inspect progress.

Close is a CAS write with no operation key. After a lost reply, inspect state
and choose an observed revision for any explicit further close. An entered
close runs in an owned async task under ordinary dispatch capacity; cancellation
or disconnect drops its response waiter, not the close task. Normal server
shutdown waits for that task. Direct Control embeddings must likewise retain
an entered close future through settlement.

## Read and watch current state

`aw_observations_read` accepts a canonical Agent or exact Turn as `target`.
Omit `after` for the current snapshot and an opaque cursor. To observe a
difference, pass that cursor as `after`; `aw_observations_watch` additionally
requires `wait_ms` in 0..30000.

Both tools return `snapshot`, `unchanged` or `stale`. A snapshot's value is
the same public Agent or exact-Turn projection used by the existing get tools.
A stale cursor requires a deliberate fresh read without `after`.

Cursors validate previously observed state and never consume events. Retrying
the same read after a lost reply does not skip the change. Each call rechecks
current origin, target and source authority; the cursor grants none. Intermediate
states may coalesce. Existing Store wake hints accelerate waiting, with a final
durable read covering missed hints at the deadline.

At most eight watches run concurrently. They use async waiting and release their
slots on cancellation or disconnect. Detaching a watch does not cancel a Turn,
advance a durable subscription or acquire execution custody.

## Results and uncertain replies

A successful tool call returns the complete original method value in
`structuredContent`. It also includes a complete JSON text copy when the result
budget permits. If the copy would exceed the budget, a short text notice replaces
only that copy. If the complete structured value cannot fit, the tool returns a
bounded `LimitExceeded` error with its factual effect state.

Application errors set `isError` and retain the shared error code, message and
`effect_state`. Native errors are not assigned MCP-reserved protocol codes.

Keep an operation key for the same create/direct-send/cancel, candidate prepare or
staged Input intent. After a lost
reply, inspect original custody with `aw_operations_get`. Queue acceptance does
not establish Turn completion, cancellation delivery does not establish settled
completion, and durable Agent publication does not establish worker readiness.
For an uncertain CAS write, inspect current state and deliberately choose a fresh
expected revision.

## Protocol and lifecycle bounds

The server uses the official rmcp 3.5.0 SDK and supports MCP **2026-07-28** and
**2025-11-25**, advertising tools only.

| Boundary | Limit |
|---|---|
| Incoming MCP frame | 200 KiB |
| Original AW control request | 192 KiB |
| Serialized complete tool result | 128 KiB |
| Concurrent native calls, including entered async close | 16 |
| Concurrent observation watches | 8 |
| Outstanding transport request IDs | 16 |

Normal responses retain their IDs until flush. Cancellation before response
writing suppresses the unstarted reply and retains that ID as a bounded
tombstone until disconnect, preventing late replies from colliding with reused
IDs. These abandoned IDs count toward the 16-ID window; cancellation does not
free capacity. Responses already being written retain their IDs until flush.

Duplicate live IDs or a full window close the connection. Reconnect and keep
original operation keys when inspecting previously accepted work. The separate
native-call bound continues to hold after an MCP waiter is cancelled.

EOF detaches observation watches and drains entered Control calls, including close. The CLI then stops
new root Queue claims, lets the already-admitted Turn finish through its original
owner, joins the root driver and withdraws only that owner's live route. Driver
stop is not Agent close: remaining Pending input stays durable and an open Agent
stays open. Shutdown may therefore wait for the active Turn; it does not add an
implicit cancellation or replay.

MCP request cancellation detaches the request; use `aw_jobs_cancel` to ask the
original owner to cancel a Turn, or `aw_agents_close` to close its Agent. Abrupt process termination cannot promise
response delivery or joined execution.

Root and newly activated child drivers share the same Queue worker body.
A coalesced wake is a hint to drain eligible input through original admission;
it is not a second queue or one-token-per-input counter. A fresh send can wake
the driver to drain both earlier retained Pending input and the new input.
Same-key replay remains observational. Task-bearing children
retain their original detached workers. The CLI joins its root driver, not every
child worker. A generic embedded ControlServer only drains its entered Control
calls; its embedding owns any driver stop and join.

The shared integration fixture exercises both supported protocol versions.
Catalog tests exercise exported schemas through AW's existing MCP client
admission path. See the [control contract](../aw-control/src/wire.rs) and
[API and protocols](../../.agents/plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md)
for the implemented subset and the planned broader surface.
