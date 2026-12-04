# aw-client

Independent pre-1.0 Rust SDK for an explicitly selected AW owner. The Unix socket client implements bounded length-prefixed JSON for the same-user Linux owner; both endpoints verify kernel peer credentials and the current owner instance. The stdio client exposes typed control v2 over the existing durable host's JSONL connection. Calls, observation and semantic operation receipts remain separate.

No HTTP client, model provider, agent loop, filesystem tool, SQLite or UI is a dependency. Local socket metadata is checked; it does not open an aw state database or load client provider configuration.

`Client::connect` opens an explicit socket; `snapshot` reads state; `call` submits typed commands; `start_follow`/`next_event` observe one run. Use another authenticated connection for cancellation while following. An ambiguous call is not automatically retried. Retain the exact `PromptInput` and use lookup-only `PromptStatus` on reconnect. Model credentials remain in the configured owner in this phase; the personal local inference bridge is future work.

See [owner contract](../../.agents/docs/LOCAL-OWNER.md) and [protocol](../../.agents/docs/LOCAL-PROTOCOL.md) for the Unix socket v1 surface.

## Typed control over existing stdio pipes

`StdioClient` supports `describe`, Agent `list/get/edit/admission/access_list/access_set`, advertised `create`, direct `send`, exact-Turn `job` observation and `cancel`, and read-only `operation` lookup. It consumes the existing v1 greeting, requires its `control_v2` capability, and uses the shared `aw-control` contracts re-exported as `aw_client::contracts`. The embedding application supplies trusted pipes; the SDK does not spawn a process or start another owner.

```rust
use aw_client::{
    contracts::{AgentRef, InputSubmission, OperationKey, SendTextRequest},
    StdioClient,
};
use tokio::io::{AsyncRead, AsyncWrite};

async fn submit<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    reader: R,
    writer: W,
    origin: &AgentRef,
    operation_key: OperationKey,
) -> aw_client::Result<InputSubmission> {
    let mut client = StdioClient::attach_to(reader, writer, origin).await?;
    client.send(operation_key, SendTextRequest {
        agent_ref: origin.clone(),
        text: "Review the current task.".into(),
        expected_revision: None,
    }).await
}
```

Retain the operation key and exact request when recovering an uncertain result. The client never reconnects or retries automatically. `attach_to` checks the server-bound origin; the embedding application must still authenticate the same host and stable principal. Matching an Agent reference alone does not establish caller authority or Store identity. Drain a spawned process's stderr independently.

After explicitly reattaching to the same authenticated owner and origin, use
`client.operation(&operation_key).await?` to observe original custody without
resubmitting its request. The result echoes the key and contains either the
original creation, send or cancellation receipt. Creation has a published Agent
ref only after Applied; sends identify their Agent and cancellations their exact
Turn. Construction, Queue and Control states remain distinct. Unresolved
construction or Control receipts can be inspected without repeating effects.
Authorization checks current origin and any published target visibility.

A missing operation means no retained locator existed at that owner's read
instant. It does not prove that a lost request had no effects, wait for an
in-flight request, or authorize an automatic retry. Corrupt or missing custody
behind an existing locator is an error. A lookup error's effect state describes
the read, not the original mutation. Lookup exposes no input text, journal
content, authority metadata, or hidden storage locator.

Acceptance records work in the original Queue. The current root Agent still needs its original host drive path to run queued work; existing child workers use their original wake and execution path. A pending submission does not imply a started Turn, and an applied cancellation receipt does not imply terminal completion.

### Create an Agent through its original owner

`create(operation_key, CreateAgentRequest)` is available when the host advertises
`agents.create`. The host supplies the trusted execution binding and existing
activation route. A successful call returns the published `AgentView`.

```rust
use aw_client::{
    contracts::{AgentView, CreateAgentRequest, OperationKey},
    StdioClient,
};
use tokio::io::{AsyncRead, AsyncWrite};

async fn create_reviewer<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    client: &mut StdioClient<R, W>,
    operation_key: OperationKey,
) -> aw_client::Result<AgentView> {
    client.create(operation_key, CreateAgentRequest {
        title: Some("Reviewer".into()),
        task: Some("Review the current project.".into()),
        ..Default::default()
    }).await
}
```

The request can select canonical Agent or settled Turn history through `from`,
an explicit `project_ref`, a title, an initial task, private/inherited/custom
access, and automatic or existing Sandbox selection. Inherited access requires
an Agent source. Without an explicit Project, history selects its source Project;
otherwise the bound origin supplies it. Cross-Project construction still obeys
the original destination and explicit-Sandbox rules. Titles are at most 160
bytes, tasks 64 KiB, and custom access lists 512 grants, within the overall frame
bound. Provider settings, execution sites and credentials are host configuration.

Every create, including one without a task, uses the caller/origin/key namespace
shared with send/cancel. Exact recovery observes the same original construction;
changing semantic arguments under an existing key conflicts.

Publication and activation are separate facts. An activation failure can follow
durable Agent publication and initial-task acceptance. After an uncertain call,
`operation(&key)` returns `OperationView::AgentsCreate(CreateAgentReceipt)`:
Prepared/Rejected/Unknown have an explicit absent target; Applied identifies the
published Agent. Applied does not establish current runtime readiness. Inspect
that receipt before deliberately recovering the exact request under the same
key. The SDK never retries, activates from a read, or generates recovery keys.

### Discover harness candidates

`harnesses_list(ListHarnessesRequest)` lists the caller’s private candidate revisions
for the attached origin or an authorized `scope_agent_ref` in the same Project.
Use a `limit` of 1–128. Pass `next_after` as `after` with the same scope to continue
in ascending digest order; null ends the listing. Use `harnesses_get(&revision)`
for the definition, or `harnesses_binding(&agent_ref)` for the selected revision.
A listed candidate need not be active. To inspect what ran, use
`harnesses_for_turn(&turn_ref)`: it returns the Turn’s original binding even
after activation. Null means there is no recorded binding for that exact Turn,
not that it ran unbound or that execution should be retried.

### Inspect and edit Agent state

`list(ListAgentsRequest)` reads one Project page of at most 256 visible Agents.
Use the returned `next_after` as the next request's `after` cursor. A full page
supplies its last Agent as the continuation; the following page can be empty.
Both the Project and cursor use checked canonical references.

State edits use a required `expected_revision` and reject operation keys:

| SDK method | Request | Result |
|---|---|---|
| `edit` | `EditAgentRequest`: Agent, expected revision, title | Current `AgentView` |
| `admission` | `SetAgentAdmissionRequest`: Agent, expected revision, open/held state | Current `AgentView` |
| `access_list` | Agent ref | Current `AgentAccessView`, requiring Manage |
| `access_set` | `SetAgentAccessRequest`: Agent, expected revision, principal, permissions | Current `AgentView` |

`permissions: None` explicitly revokes a grant. On the wire it is a required
JSON null; omitting the field is malformed. ACL responses contain at most 512
entries and preserve original principal kinds and grant revisions.

```rust
use aw_client::{
    contracts::{AgentRef, AgentView, EditAgentRequest},
    StdioClient,
};
use tokio::io::{AsyncRead, AsyncWrite};

async fn rename<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    client: &mut StdioClient<R, W>,
    agent: &AgentRef,
    title: String,
) -> aw_client::Result<AgentView> {
    let current = client.get(agent).await?;
    client.edit(EditAgentRequest {
        agent_ref: agent.clone(),
        expected_revision: current.revision,
        title,
    }).await
}
```

The original owner checks the revision and current authority when applying the
change. A concurrent edit can therefore cause a conflict. Results are current
state snapshots and can include subsequent changes; they are not immutable
receipts. A lost response leaves the change uncertain. Inspect current state
and deliberately select a fresh revision before another edit; there is no
automatic retry or keyed `operation` lookup for these state changes.
Holding admission does not cancel an already running Turn.

### Observe execution and its public result

Once a submission has an allocated Turn, `client.job(&turn_ref).await?` reads
that exact Turn from its original owner. The result echoes the complete Turn
reference and returns `observation: None` when the authorized lookup finds no
retained Turn at that instant. It does not select the current Turn or infer an
outcome from Queue or Control receipts. The call performs one read; the SDK
never polls, resumes execution, or retries on the caller's behalf.

```rust
use aw_client::{contracts::{JobLookup, TurnRef}, StdioClient};
use tokio::io::{AsyncRead, AsyncWrite};

async fn observe<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    client: &mut StdioClient<R, W>,
    execution_ref: &TurnRef,
) -> aw_client::Result<JobLookup> {
    client.job(execution_ref).await
}
```

The observation keeps three facts separate: the original execution status,
whether its result attached to history, and any unknown provider dispatch.
A retained result includes its public answer and tool-effect reconciliation
flag. A missing result leaves reconciliation unknown; it is not an empty
answer or a promise that effects settled. Paid results remain visible when
history attachment is pending or conflicted, subject to current source
visibility. Provider-private reasoning and context are excluded.

Public answers contain at most 64 KiB of UTF-8 and carry an explicit
`answer_truncated` flag. The complete answer stays with its original owner.
This bounded `jobs.get` contract accepts canonical Turn references only;
finite Job references and streaming observations are not supported yet.
