# aw-client

Independent pre-1.0 Rust SDK for an explicitly selected AW owner. The Unix socket client implements bounded length-prefixed JSON for the same-user Linux owner; both endpoints verify kernel peer credentials and the current owner instance. The stdio client exposes typed control v2 over the existing durable host's JSONL connection. Calls, observation and semantic operation receipts remain separate.

No HTTP client, model provider, agent loop, filesystem tool, SQLite or UI is a dependency. Local socket metadata is checked; it does not open an aw state database or load client provider configuration.

`Client::connect` opens an explicit socket; `snapshot` reads state; `call` submits typed commands; `start_follow`/`next_event` observe one run. Use another authenticated connection for cancellation while following. An ambiguous call is not automatically retried. Retain the exact `PromptInput` and use lookup-only `PromptStatus` on reconnect. Model credentials remain in the configured owner in this phase; the personal local inference bridge is future work.

See [owner contract](../../.agents/docs/LOCAL-OWNER.md) and [protocol](../../.agents/docs/LOCAL-PROTOCOL.md) for the Unix socket v1 surface.

## Typed control over existing stdio pipes

`StdioClient` supports `describe`, `get`, direct `send`, and exact-Turn `cancel`. It consumes the existing v1 greeting, requires its `control_v2` capability, and uses the shared `aw-control` contracts re-exported as `aw_client::contracts`. The embedding application supplies trusted pipes; the SDK does not spawn a process or start another owner.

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

Acceptance records work in the original Queue. The current root Agent still needs its original host drive path to run queued work; existing child workers use their original wake and execution path. A pending submission does not imply a started Turn, and an applied cancellation receipt does not imply terminal completion.
