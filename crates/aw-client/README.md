# aw-client

Independent pre-1.0 Rust SDK for an explicitly selected AW owner. The Unix socket client implements bounded length-prefixed JSON for the same-user Linux owner; both endpoints verify kernel peer credentials and the current owner instance. The stdio client exposes typed control v2 over the existing durable host's JSONL connection. Calls, observation and semantic operation receipts remain separate.

No HTTP client, model provider, agent loop, filesystem tool, SQLite or UI is a dependency. Local socket metadata is checked; it does not open an aw state database or load client provider configuration.

`Client::connect` opens an explicit socket; `snapshot` reads state; `call` submits typed commands; `start_follow`/`next_event` observe one run. Use another authenticated connection for cancellation while following. An ambiguous call is not automatically retried. Retain the exact `PromptInput` and use lookup-only `PromptStatus` on reconnect. Model credentials remain in the configured owner in this phase; the personal local inference bridge is future work.

See [owner contract](../../.agents/docs/LOCAL-OWNER.md) and [protocol](../../.agents/docs/LOCAL-PROTOCOL.md) for the Unix socket v1 surface.

## Typed control over existing stdio pipes

`StdioClient` supports `describe`, `get`, direct `send`, exact-Turn `job` observation and `cancel`, and read-only `operation` lookup. It consumes the existing v1 greeting, requires its `control_v2` capability, and uses the shared `aw-control` contracts re-exported as `aw_client::contracts`. The embedding application supplies trusted pipes; the SDK does not spawn a process or start another owner.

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
original send receipt with its Agent ref or the original cancel receipt with its
exact Turn ref. Queue and Control states remain distinct; unresolved
Prepared/Unknown/Inspected controls can be observed without redelivery.
Authorization is checked against current origin and target visibility.

A missing operation means no retained locator existed at that owner's read
instant. It does not prove that a lost request had no effects, wait for an
in-flight request, or authorize an automatic retry. Corrupt or missing custody
behind an existing locator is an error. A lookup error's effect state describes
the read, not the original mutation. Lookup exposes no input text, journal
content, authority metadata, or hidden storage locator.

Acceptance records work in the original Queue. The current root Agent still needs its original host drive path to run queued work; existing child workers use their original wake and execution path. A pending submission does not imply a started Turn, and an applied cancellation receipt does not imply terminal completion.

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
