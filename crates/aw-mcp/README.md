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

The current authoring profile exposes Agent control and observation. Live
harness programming, remote HTTP serving, Tasks, resources and prompts are
future additions.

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

## Tools and arguments

Discovery selects the supported methods from the shared typed catalog. Creation
appears only when the host has supplied its trusted creator.

| MCP tool | AW method | Write identity |
|---|---|---|
| `aw_system_describe` | `system.describe` | Read |
| `aw_agents_get` | `agents.get` | Read |
| `aw_agents_list` | `agents.list` | Read |
| `aw_agents_create` | `agents.create` | Required operation key |
| `aw_agents_edit` | `agents.edit` | Required expected revision |
| `aw_agents_admission` | `agents.admission` | Required expected revision |
| `aw_agents_access_list` | `agents.access.list` | Read |
| `aw_agents_access_set` | `agents.access.set` | Required expected revision |
| `aw_agents_send` | `agents.send` | Required operation key |
| `aw_jobs_get` | `jobs.get` | Read |
| `aw_jobs_cancel` | `jobs.cancel` | Required operation key |
| `aw_operations_get` | `operations.get` | Lookup by original operation key |

Tool arguments are flat original method parameters. For example, the arguments
to `aw_agents_send` are:

```json
{
  "agent_ref": "/d:local/i:alice/p:repo/a:root",
  "text": "Review the current change.",
  "operation_key": "review-change-1"
}
```

Only create/send/cancel extract `operation_key` into the AW mutation envelope.
The arguments to `aw_operations_get` are
`{"operation_key":"review-change-1"}`; its key stays in the original lookup
parameters. MCP JSON-RPC IDs correlate responses and are independent of these
stable operation keys.

CAS state writes require decimal-string `expected_revision` and reject an
operation key. For access revocation, provide explicit `"permissions": null`;
omitting permissions is malformed. References must be fully canonical.
Unknown authority fields are rejected.

Input schemas come from the existing `aw-control` DTOs through its optional
`schema` feature. The adapter uses `Method::params_schema()`,
`OperationKey::schema()`, `Call::decode_params()` and `Request::new()`.
There is one request model shared by native control, the attached SDK and MCP.
Typed validation remains authoritative for UTF-8 byte limits, integer overflow
and relationships between fields.

## Results and uncertain replies

A successful tool call returns the complete original method value in
`structuredContent`. It also includes a complete JSON text copy when the result
budget permits. If the copy would exceed the budget, a short text notice replaces
only that copy. If the complete structured value cannot fit, the tool returns a
bounded `LimitExceeded` error with its factual effect state.

Application errors set `isError` and retain the shared error code, message and
`effect_state`. Native errors are not assigned MCP-reserved protocol codes.

Keep an operation key for the same create/send/cancel intent. After a lost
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
| Concurrent native Control calls | 16 |
| Outstanding transport request IDs | 16 |

Normal responses retain their IDs until flush. Cancellation before response
writing suppresses the unstarted reply and retains that ID as a bounded
tombstone until disconnect, preventing late replies from colliding with reused
IDs. These abandoned IDs count toward the 16-ID window; cancellation does not
free capacity. Responses already being written retain their IDs until flush.

Duplicate live IDs or a full window close the connection. Reconnect and keep
original operation keys when inspecting previously accepted work. The separate
native-call bound continues to hold after an MCP waiter is cancelled.

EOF ends the connection and drains entered Control calls. It does not close
Agents, cancel Turns or retry accepted work. MCP cancellation detaches the
request; use `aw_jobs_cancel` to ask the original owner to cancel a Turn.
Abrupt process termination cannot promise response delivery.

**Root execution requires an active driver.** This adapter adds no root wake
driver, so a root submission can remain Pending. Task-bearing children created
through the host continue to use their original workers.

The shared integration fixture exercises both supported protocol versions.
Catalog tests exercise exported schemas through AW's existing MCP client
admission path. See the [control contract](../aw-control/src/wire.rs) and
[API and protocols](../../.agents/plans/live-programmable-harness-2026-11-28/API_AND_PROTOCOLS.md)
for the implemented subset and the planned broader surface.
