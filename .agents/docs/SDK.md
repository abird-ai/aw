# Rust SDK

## Submit ordered text and media in Rust

Enable `prompt-media` on `aw-agent-core` and `aw-providers` for stock HTTP delivery. Construct each `PromptMedia` from original file bytes. Cloning it shares the same immutable payload. For a PNG-only build, the `prompt-image` feature and the original `TurnOptions.image` field remain available without the extra image and container readers.

```rust
use aw_agent_core::{PromptMedia, PromptPart, TurnOptions};

let options = TurnOptions {
    parts: vec![
        PromptPart::Media(PromptMedia::from_bytes(before_jpeg)?),
        PromptPart::Text("Here is the updated screen.".into()),
        PromptPart::Media(PromptMedia::from_bytes(after_webp)?),
    ],
    ..Default::default()
};
let turn = agent.prompt_with_options(
    "Compare the two screenshots.", &options, std::future::pending(), |_| Ok(())
).await?;
```

A nonempty ordinary prompt precedes the explicit parts. Pass `""` for a media-first message. The provider receives those parts on the original user message on each model round of the Turn. A custom provider can locate it with `options.projected_user_message(context.turn_id, messages)` after context hooks have run. Text history contains the explicit text and a MIME label for each media part. The original bytes are scoped to this Turn. Supply them again to give a later Turn access. SDK callers using exhaustive struct literals should add the new fields or use `..Default::default()` for `TurnOptions` and `ModelFacts`. For durable input, the private browser owner pins the bytes to an Actor Input and the journal resolves them for the original Turn. The direct SDK options above apply to in-memory submissions. [Durable browser input](BROWSER-WORKSPACE.md#attach-media-to-a-private-prompt)

`selection.validate_turn_options(&options)` checks the adapter and its recorded model facts without a network request. An application can use this to decide whether to offer transcription, frame sampling or another model. `agent.prompt_as_with_options` submits through the explicitly selected provider and repeats admission against its current grant. Unknown model capabilities can still produce a refusal from the endpoint. The [CLI matrix](CLI.md#r12--machine-readable-stdout-and-stdio-rpc) lists the supported media for each stock adapter.

With the optional `structured-output` feature and a compatible Responses target, set `TurnOptions.output_schema` using `OutputSchema::from_slice(schema_bytes)`. Keep the selected schema and call `schema.answer(&turn)` to read the validated JSON or distinguish a refusal, incomplete response or validation failure. The invocation records retain reported usage.

For a private SQLite Actor Input, the owner pins the schema with the keyed admission. After settlement, an embedding with `aw-store/structured-output` can call `store.web_receipt_with_result(&actor, &request_id)?`. The optional result carries `Option<StructuredAnswer>` and a `UsageSummary` for the original Turn. A missing token count means a provider round omitted that metric. With a same-user socket, an attached Rust client can read the same receipt without retaining the prompt or opening SQLite.

```rust
let reply: serde_json::Value = client
    .call(aw_client::Command::PromptReceipt { request_id })
    .await?;
let receipt = &reply["receipt"];
```

`aw attach --server-socket PATH --attach-receipt REQUEST_ID` performs this same read. The owner advertises `prompt-receipt` in its native hello. [Browser submission and recovery](BROWSER-WORKSPACE.md#request-a-structured-final-answer)

An eligible native attachment can also submit a strict schema on its original
Actor Input. Check the owner snapshot's `structured_answers` flag. Prepare the
ordinary `PromptInput`, set its optional `output_schema` JSON value, and submit
through `Command::Prompt`. The same schema must be included in an exact
`Command::PromptStatus` lookup. A missing field retains the text-only contract;
a supplied null or unsupported schema is refused. [Native attachment and machine-readable submission](LOCAL-PROTOCOL.md#submit-and-observe-an-exact-prompt)

## Inspect a contract without starting a host

With `aw-control/schema`, `catalog::lookup("jobs.read")` returns the Control version and JSON Schemas for the parameters and success payload. Check the bound host’s `system.describe` for method availability. On MCP, `tools/list` also describes the target kinds offered by this connection. A finite mutation checks the issuing Agent's current authority at the owner. A valid v2 envelope for an unimplemented method receives `unsupported` / `not_started`.

`Method::result_schema()` describes the serialized success payload. For `jobs.read`, the attached client decodes a `StreamPage` and checks its target, stream and byte range against the request.

## Discover the active Turn

On a Linux owner with `--server-control --server-control-agent`, attach to the saved Agent ref and check `client.supports_agent_observation()`. Call `client.jobs_get(origin.clone())`. In a `JobSnapshotValue::Agent`, `agent.active_turn_ref()?` yields the exact `TurnRef` when a readable Turn is running. Save it for subsequent Turn-scoped requests. A conditional read using the Agent snapshot’s `version` can wait for a change while the Agent is idle. MCP Inspect and Work select this read with `--mcp-observe-agent`. Inspect also serves the current snapshot at `aw://origin/job`. [Runnable example](../../examples/sdk-client/README.md#discover-the-active-turn)

Native Agent and Turn status uses the same disclosure checks as versioned snapshots. A group change can wake a pending read and revoke access without changing the Agent’s revision. Agent View alone does not reveal the owner’s Queue. Never use a saved revision or version as permission to read.

For native Jobs and model history-source navigation, `aw::agent_jobs::resolve_agent_reference` resolves `^` to the current Agent’s visible parent, never the parent of another branch in its Session. A history fork alone establishes no parent. Resolution does not authorize a subsequent read or operation; attached clients still use their canonical refs.

The model `agent` constructor binds the parent Turn and ToolCall ID to the **literal** `from` selector. Retrying `from: "."` with the equivalent canonical ref conflicts. Exact replay checks current visibility of the original child without resolving the selector again, selecting an account or starting another Turn. Older fork receipts that recorded only a resolved ref cannot prove the spelling. Inspect the original child instead of submitting a new call.

For native direct-parent controls, `SessionStore::subagent_for_child_branch` checks View on both ends of a delegation, the existing Session access check, and the exact child branch. A readable root without a relation returns `None`; a sibling of a delegated child is refused. The Session-level inventory method is not a control check.

## Page the bound Agent's Turn history

Start the Linux owner with `--server-control --server-control-turn-history`. Check `client.supports_turn_timeline()` and call `client.jobs_list_turns(ListTurnsRequest::new(origin.clone(), 16))`. Save the returned `next_cursor` to continue through the same set of Turns after reconnecting. On the next request assign it to `request.cursor`. A fresh request includes later admissions. If the owner restarts, start a new listing.

The page contains refs in original admission order, newest first. When exact Turn observation is also enabled, use `jobs_get(turn)` for the status, visible result and original harness selection of a listed Turn. MCP Inspect and Work select history with `--mcp-turn-history`. [Runnable example](../../examples/sdk-client/README.md#page-the-bound-agents-turn-history)

## Page a private child’s Turn history

Enable `--server-control-child-history` on the running Linux owner. Call `Client::into_control_for_child_history(&parent, &creation_key)`, take the child ref from `selected_child_history_agent()`, and build the page with `ListTurnsRequest::new(child.clone(), limit)`. Reuse `jobs_list_turns` and its `next_cursor` after reconnecting to the same child on its original live registration. The parent’s creation key identifies the child even when several siblings have the same Turn numbers. [Attached MCP Inspect](../../crates/aw-mcp/README.md#page-a-private-childs-turn-history)

## Process a bounded number of Turn-history pages

On either timeline attachment, `turn_history_pages(request, max_pages)` borrows the client. Each `next().await?` fetches at most one page. For example, this reads up to four pages of 16 Turns starting at the supplied cursor.

```rust
use aw_client::contracts::ListTurnsRequest;

let mut request = ListTurnsRequest::new(agent, 16);
request.cursor = saved_cursor;
let mut pages = client.turn_history_pages(request, 4);
while let Some(page) = pages.next().await? {
    // Application transaction: apply the refs and save the continuation together.
    apply_and_checkpoint(&page.turns, page.next_cursor.as_deref())?;
}
```

Record completion when a processed page has `next_cursor == None`. If the budget runs out with a continuation, pass that cursor to a new pager on the same live timeline. A zero-page budget leaves the checkpoint untouched. If processing fails, discard the pager and resume from the last committed continuation. Until the first page is committed, starting over takes a fresh listing. [Stock consumer](../../examples/sdk-client/README.md#page-the-bound-agents-turn-history)

## Observe an exact Turn after reconnecting

Enable `--server-control --server-control-turns` on the running Linux owner. Save the canonical `TurnRef` and the snapshot's opaque version. Reconnect to its issuing Agent, check `client.supports_turn_observation()` and call `client.jobs_get(turn)`. To compare with an earlier read, pass `after` and an optional bounded `wait_ms` on the same request. An attached MCP Inspect client selects that Turn with `--mcp-turn TURN_REF`.

In a Turn snapshot, `value.job.observation` carries the status and any public result visible to the reader. `value.admitted_harness` describes the Turn's admission. When visible and bound, it includes the immutable harness revision and the binding revision that admitted this Turn. If the call reports a stale version, read a fresh snapshot under current authority. [Runnable Rust and MCP workflow](../../examples/sdk-client/README.md#observe-an-exact-turn-on-the-running-owner)

To request cancellation of that foreground Turn, enable `jobs.cancel` in the owner's `--server-control-writes`. Check `client.supports_turn_cancel()`, retain a new operation key and call `client.jobs_cancel` with that key and the original Turn ref. An `applied` receipt means the owner signaled the running Turn. Recover a lost reply with `client.operation(&key)` and observe settlement with `jobs_get`. An MCP Work attachment also selects `--mcp-turn TURN_REF --mcp-writes jobs.cancel`. [Rust and MCP cancellation example](../../examples/sdk-client/README.md#cancel-the-exact-foreground-turn)

## Recover a direct send after an owner restart

On the running Linux owner, select `agents.send` in `--server-control-writes` and use the bound Agent’s `send`, or its `run` with a bounded read budget. MCP Work independently selects `--mcp-writes agents.send`. [Send from Rust or MCP](../../examples/sdk-client/README.md#submit-to-the-running-agent)

Keep the original operation key, principal, origin and target. When the Linux owner reopens the same SQLite Session, `operations.get` can recover a direct send accepted by its earlier queue driver. A settled Input identifies the exact Turn. Enable `--server-control-turns` for its status, answer and admitted harness. MCP Inspect can recover the key with `aw_operations_get`, then select the recovered Turn with `--mcp-turn` for `aw_jobs_get`. [Runnable consumer](../../examples/sdk-client/README.md#recover-a-direct-send)

An embedded owner driving its own bound Agent can retain the `PreparedAgentSend` across `Service::accept_host_send` and `Service::admit_bound_send`. Acceptance gives the caller a durable Input receipt. If another Input is next, admission returns `QueueAdmission::Idle` and leaves the queue in order. On `Claimed`, run the original Agent with its frozen provider selection inside the returned execution permit. [Native owner workflow](../../tests/host_execution.rs)

A Rust MCP embedding can use `Client::into_mcp_tasks_stream(&origin)` on an owner offering `mcp-tasks`. After the upgrade, its MCP peer negotiates the submission Tasks extension with the original owner. The `aw mcp attach` command provides this bridge for stdio clients. [Connection setup and recovery](../../crates/aw-mcp/README.md#submission-tasks-on-a-running-owner)

## List finite Jobs created by a Turn

When `client.supports_finite_list()` is true, pass the canonical Turn ref and a limit from 1 to 64. The page contains canonical refs for directly published finite Jobs. For example, a background batch contributes one Graph ref. Pass a listed ref directly to `jobs_get` for the original Process or Graph status. The model’s native Jobs tools can also inspect individual nodes.

```rust
use aw_client::contracts::{JobSnapshot, JobSnapshotValue, ListChildrenRequest};

let mut cursor = None;
loop {
    let page = client.jobs_list(ListChildrenRequest {
        turn: turn.clone(),
        cursor,
        limit: 32,
    }).await?;
    for reference in page.children {
        if let JobSnapshot::Snapshot { value: JobSnapshotValue::Finite { job }, .. } =
            client.jobs_get(reference).await?
        {
            println!("{} {} {}/{}", job.job_ref.as_str(), job.state.as_str(), job.finished, job.total);
        }
    }
    let Some(next) = page.next_cursor else { break };
    cursor = Some(next);
}
```

Continue through an empty page if it carries `next_cursor`. With the same caller, origin and live host, the attached Rust client and MCP can resume each other's cursors. The host checks current access to both Agents, Turn history and the original Job publication before releasing each page. If an access grant changes or the target's manager registration is replaced, restart the listing with current authority. Use `events.read` with a committed checkpoint for a crash-recoverable Histate index.

A finite snapshot reports the exact Job ref, its kind, state, settlement and finished/total node counts. A Job can finish with an unknown outcome. An unresolved journal transition can also report `unknown` while work is outstanding, so use `settled` to distinguish the two cases. To wait for visible status to change, pass the same ref, the returned `version` as `after`, and `wait_ms` up to 30,000. An `unchanged` response retains the version. After `stale`, request a fresh snapshot under current authority. The original manager must still serve the Job. A host restart can make the ref unavailable. Status reads preserve output delivery and acknowledgement credits.

Native finite `jobs_get({ref, rev, wait_ms})` has a different wait condition. A positive wait observes settlement of the exact root or node, not new output or a change to `rev`; an older `rev` does not make it return early. At the deadline it returns current status. An unknown journal ends the wait without proving settlement. To wait for bytes or writer EOF, use `jobs_read` with an absolute offset. Cancelling an observation does not stop the Process.

The model's `jobs_list({ref, scope: "children", limit})` uses the same publications and live Job manager under its tool grant. Native Rust tools can request a structured page with `JobRuntime::list_turn_children_page(ctx, &request)`. Resume a model cursor through that tool path using its original listing grant.

For a model or native Agent tree listing (`scope: "tree"`), continue with the cursor from the last page you received. If an ancestor becomes hidden, the next page skips its descendants even if you can still read one directly. Once a page has advanced to a sibling, regranting access does not rewind that cursor. Start a fresh listing to see the restored subtree and Jobs published since the original listing began.

## Cancel a listed Process or Graph

Use the root returned by `jobs.list` for either kind. The bound origin must be the issuing Agent. On the running Linux owner, include `jobs.cancel` in `--server-control-writes`. An attached MCP Work connection must also select it with `--mcp-writes`. Portable finite cancellation requires a persistent Store to retain the operation key across restart. A fresh request needs the original publisher, its native `jobs_cancel` grant and Actor Envelope, current Store Control and the original writer. On MCP Work, Harness or Authoring, inspect the `aw_jobs_cancel` input schema in `tools/list` for finite root support.

```rust
use aw_client::contracts::CancelJobRequest;

// The application saves key, origin and job_ref before sending.
let request = CancelJobRequest {
    target: job_ref.clone().into(),
    expected_revision: None,
};
let receipt = client.jobs_cancel(key.clone(), request).await?;
let status = client.jobs_get(job_ref).await?;
```

`applied` records that the original owner accepted this stop request. Inspect `job.settled` in the finite snapshot for completion, using its opaque version and a bounded wait if needed. Omit `expected_revision` unless you have the native Job sequence. A stale sequence produces a `rejected` receipt. The snapshot version is a separate opaque comparison token.

After a lost reply, reattach to the same authenticated Store, principal and Agent origin. Call `client.operation(&key)` or `aw_operations_get` with that key. A recorded outcome survives retirement of the live Job while the caller can still view the original Turn. An interrupted claim can return `unknown`. Repeating the key recovers the original claim without dispatching another cancellation. Changing the target or revision requires a new intent and key.

## Send text or EOF to a live Process

When the bound host advertises `jobs.send`, address the listed Process root or an exact interactive shell node from a Graph. For a standalone Process, pass `{"command":"cat","background":true,"interactive":true}` to the shell constructor. For a Graph, set `background: true` on the Graph and `interactive: true` on its shell node. Each write needs the issuing Agent's live `jobs_send`, original shell and independent `process.input` grants, and a persistent Store. A Rust host opts in through `LocalToolOptions::process_input`. For an interactive shell on the running Linux owner, give `aw agent` its shell grant, `--tools-process-input`, `--server-control` and `--server-control-writes jobs.send`. An attached Rust client can use that socket directly. For MCP, also select `--mcp-profile work --mcp-writes jobs.send` on `aw mcp attach`. Each write list accepts a comma-separated subset of `agents.send,jobs.ack,jobs.send,jobs.cancel,events.subscribe`, or `none`. Both lists default to `jobs.ack`. Rust embeddings can pass a `FiniteJobWrites` selection for Job methods to `aw::web::serve_local_owner_with_writes` or `aw_mcp::server::serve_stdio_attached_with_writes`. For example, `FiniteJobWrites { send: true, ..FiniteJobWrites::NONE }` selects stdin.

```rust
use aw_client::contracts::{Disposition, ProcessInput, SendJobRequest};

// Save both keys and the target before submitting. Use job.node(n)? for a Graph.
let write = SendJobRequest::Process {
    target: target.clone(),
    input: ProcessInput::Text { text: "hello\n".into() },
    rev: None,
};
let receipt = client.jobs_send(write_key.clone(), write).await?;
if receipt.disposition == Disposition::Applied {
    let close = SendJobRequest::Process { target, input: ProcessInput::Eof {}, rev: None };
    client.jobs_send(eof_key.clone(), close).await?;
}
```

Text is UTF-8, up to 64 KiB, and is written exactly as supplied. EOF closes the writer. An `applied` receipt records the original writer's completion and the native Job revision reserved for that handoff. The child can process the bytes later. Use `jobs.read` for output and `jobs.get` for settlement.

After losing a reply, use `operations.get` with the saved key on the same Store, principal and Agent. A claimed request can report `unknown` while the OS writer is still running. A lost OS result can leave it `unknown` indefinitely, even if a prefix reached the child. Reusing the exact key cannot write the input again. Changing the target, text, EOF or revision conflicts with an existing claim. Requests denied before admission leave the key unused.

## Read retained Job output

On a host advertising `jobs.read`, pass a Process ref directly or select a Graph node by its one-based coordinate. For a Process, choose `stdout`, `stderr` or `result`. A native file operation exposes `result`. The original Agent must hold the `jobs_read` grant and the original producer grants must still authorize the output. A different Agent can have permission to see the Job’s status while its output stays private.

```rust
use aw_client::contracts::{FiniteJobKind, ReadStreamRequest, Stream};

let (target, view) = match job.kind {
    FiniteJobKind::Process => (job.job_ref.clone(), Stream::Stdout),
    FiniteJobKind::Graph => (job.node(1)?, Stream::Result),
};
let page = client.jobs_read(ReadStreamRequest {
    target, view, offset: 0.into(), limit: 4096,
}).await?;
```

For standalone MCP, `aw mcp serve --stdio --tools-mode read-only --tools-root ./repo --tools-allow read,batch` lets the Agent create a Graph of file reads under `./repo`. Selecting the finite constructor `batch` also grants its standard Jobs controls, including `jobs_read`. Selecting `read` alone supplies file access. The default local tool mode is `off`. Use the usual provider and Session options.

The offset and limit count raw bytes. The default page holds exact UTF-8 text, up to 16 KiB per call and subject to the owner’s configured limit. A byte range that includes invalid UTF-8 or cuts a scalar returns an error. For a split scalar, retry with a byte range ending at a character boundary.

Use `next_offset` to continue through currently retained bytes. If it is absent and `writer_finished` is false, more output can arrive at `offset + text.len()`. Save your offset after processing the page. Retrying the same range reads retained output again, subject to current access and retention. Portable reads leave the producer’s delivery and acknowledgement credits untouched.

## Read binary output

For standalone RPC, bind the original SQLite Session at startup with `aw rpc --agent-stdio --state-dir STATE --session-id SESSION_ID` and the Agent’s existing tool configuration. The stdio owner offers binary reads in its greeting, and `client.supports_binary_read()` also checks the latest `jobs.read` advertisement. Reconnect if the host first enables the profile after attachment. Use `jobs_read_binary` for any retained byte range, including one that splits a UTF-8 character. Rust receives the decoded bytes directly.

```rust
use aw_client::contracts::{ReadStreamRequest, Stream};

let page = client.jobs_read_binary(ReadStreamRequest {
    target: job.job_ref.clone(), view: Stream::Stdout, offset: 0.into(), limit: 4096,
}).await?;
let resume_at = page.offset.get() + page.bytes.len() as u64;
```

On MCP, check the input schema of `aw_jobs_read` for `encoding`, then pass `"encoding":"base64"`. A response containing `"base64":"/wA="` carries the two bytes `ff 00`. Its raw end is `offset + 2`. The byte limit, continuation, truncation and retention fields have the same meaning for both representations.

Rust embedders constructing raw Control results can use `ResultValue::JobsRead(page.into())` or `JobPayload::Read(page.into())`. To inspect a raw result, match `StreamReadPage::Text(page)` or `StreamReadPage::Binary(page)`. The typed `jobs_read` and `jobs_read_for_ack` methods still return `StreamPage`.

The [runnable finite-copy example](../../examples/sdk-client/README.md#copy-a-finite-output-stream) saves each page and its ACK key together, resumes at the saved raw-byte offset, and exports the complete stream offline. On Linux, start the original owner with `aw agent --server-control`. Use `aw attach --server-socket PATH --attach-control-origin` for initial discovery, then `aw attach --server-socket PATH --attach-control-stdio ORIGIN` with the saved Agent ref. Further pages require the original live JobManager. The original Store can recover an ACK after that JobManager exits.

To inspect the same running Linux Process from an MCP client, launch `aw mcp attach --stdio --server-socket PATH ORIGIN` with its saved Agent ref. Inspect can read retained ranges and recover an earlier ACK receipt. Its reads leave delivery credit with the original consumer. [Attached MCP tools and examples](../../crates/aw-mcp/README.md#inspect-a-running-linux-owner-over-stdio)

For acknowledged delivery on an exact node, use `jobs_read_binary_for_ack` in Rust or add `"for_ack":true` on an eligible MCP connection. Text and binary reads for the same consumer and stream share one delivered prefix. The ACK boundary is the raw offset through which your application has processed output.

## Acknowledge output after processing it

For MCP on a running Linux owner, use `aw mcp attach --stdio --server-socket PATH --mcp-profile work ORIGIN`. Work offers credited reads when the bound owner advertises ACK. Inspect is the default. Both profiles can recover an existing receipt with `aw_operations_get`. [MCP Work and recovery](../../crates/aw-mcp/README.md#acknowledge-output-with-attached-work)

When the host advertises both `jobs.read` and `jobs.ack`, use `jobs_read_for_ack` to enroll this consumer on one node stream. Select `job.node(1)?` for a Process or the desired one-based coordinate for a Graph. Delivery starts at byte zero. A later read can overlap a previously delivered page or start at its end. A gap is refused. Ordinary `jobs_read` remains available for inspecting any retained byte range.

```rust
use aw_client::contracts::{AckBoundary, AckNodeRequest, ReadStreamRequest, Stream};

let node = job.node(1)?;
let page = client.jobs_read_for_ack(ReadStreamRequest {
    target: node.clone(), view: Stream::Stdout, offset: 0.into(), limit: 4096,
}).await?;
let through = page.offset.get() + page.text.len() as u64;

// Process the page and save the offset and ACK key in your application first.
let receipt = client.jobs_ack(ack_key.clone(), AckNodeRequest {
    node, boundary: AckBoundary::Through { stream: Stream::Stdout, through: through.into() },
}).await?;
```

After losing a page reply, read the same offset again while the output is retained. After losing an ACK reply, call `operations.get` with the saved key. Attached Rust and MCP share a consumer when the Store and its restore generation, the authenticated user and principal, and the Agent origin match. A new connection with that identity can resume its credit. The native producer and other output owners keep their own acknowledgements.

`AckBoundary::Finish {}` explicitly discards any unread remainder of **this consumer’s enrolled streams on a terminal node**. Use a separate key for that decision. In an applied receipt, `changed` reports whether the acknowledgement advanced and `released` reports whether the selected output was physically released. Other owners can keep it retained. If native cleanup fails after the acknowledgement advances, the receipt records that advance with `released: false`. A rejected claim can return `failed`; an interrupted claim can stay `unknown` and its key prevents a second dispatch.

## Prepare two native revisions from one installation

Include both exact bindings in the inventory passed to `FrozenComponents::from_resolved`
(or `from_snapshot`). In its callback, resolve each revision against its own key.
For example, call `resolver.loop_strategy(&serial_ref, &serial_key)?` and
`resolver.loop_strategy(&parallel_ref, &parallel_key)?` for two revisions of the
same Strategy. Use `installed.prepare(draft)?` for either candidate; each draft
must declare just one pin for that logical Strategy. There is no default or
latest-revision lookup. Preparation does not change a running Agent.

With `aw-host` features `service,harness`, the installation itself implements
`HarnessResolver`: pass `Arc::new(installed)` to the driver's resolver slot.
An absent pin returns `Unavailable`, not another revision. Activation still
rechecks the authorized candidate and binding before installation.

## Bound a request without changing its grants

A trusted embedding can pass `origin.for_request(&stop, deadline, &charge)` instead of `&origin` to a Service facet. Supply the original cancellation token, absolute Tokio deadline and shared admission callback. The Service charges once per public call, not once per Store read or observation wake. `Control::with_request_limits` binds the same window to an attached/MCP endpoint. Neither a wire parameter nor a reconnect renews that window. An expired watch detaches; it does not cancel the Agent. Once a mutation enters its owner, inspect its factual receipt rather than treating a timeout as permission to retry.

## Use the same operation from Rust, MCP or a model

Discover the capabilities of the bound host with `system.describe`. `aw mcp attach` defaults to `inspect`. Standalone `aw mcp serve` defaults to `work` and supports additional profiles. For standalone serving, select `--mcp-profile harness` to add harness authoring, or `--mcp-profile authoring` for every available Control operation. The attached SDK sends typed Control calls. MCP uses flat arguments and the `aw_` prefix. A local durable Agent exposes the following additional model tools only when selected by its host. The same Store, caller and Agent authorize each operation.

| Intent | Attached Rust client | MCP | Model |
|---|---|---|---|
| Prepare a definition or derive an immutable revision | `harnesses_prepare(key, spec)` | `aw_harnesses_prepare` | `harness({definition})` or `harness({from, changes})` |
| Rediscover private candidate refs | `harnesses_list(ListHarnessesRequest)` | `aw_harnesses_list` | `harnesses_list({limit})` |
| Read an exact candidate | `candidate.get(&mut client)` or `harnesses_get(&revision)` | `aw_harnesses_get` | `harnesses_get({revision})` |
| Compare two candidate revisions | `harnesses_diff(DiffHarnessRequest { before, after })` | `aw_harnesses_diff` | `harnesses_diff({before, after})` |
| Create work with an initial selection | `create(key, AgentSpec::new(title).harness(revision))` | `aw_agents_create` | `agent({task, harness_revision})` with subagents and harness selection enabled |
| Recover a prior keyed write | `operation(&key)` | `aw_operations_get` | `operations_get({operation_key})` |
| Page the bound Agent’s Turn refs | `jobs_list_turns(ListTurnsRequest::new(origin, limit))` | `aw_jobs_list({scope: "turns", ref, cursor?, limit})` | `jobs_list({scope: "turns", ref, cursor?, limit})` under its model tool grant |
| List a Turn’s direct finite Jobs | `jobs_list(ListChildrenRequest { turn, cursor, limit })` | `aw_jobs_list({ref, cursor?, limit})` | `jobs_list({ref, scope: "children", limit})` |
| Read current Agent, Turn, durable source or finite Job state | `jobs_get(target)` | `aw_jobs_get` | `jobs_get({ref})` |
| Wait for visible snapshot data to change | `jobs_get(GetJobRequest { target, after, wait_ms })` | `aw_jobs_get({ref, after, wait_ms})` | Agent, Turn or durable source: `jobs_get({ref, after, wait_ms})`. For a native finite Job, `jobs_get({ref, wait_ms})` waits for settlement instead. |
| Read retained Process or Graph-node output | `jobs_read(ReadStreamRequest { target, view, offset, limit })` | `aw_jobs_read({ref, view, offset, limit})` | `jobs_read({ref, view, offset, limit})` |
| Deliver an exact node page for later ACK | `jobs_read_for_ack(request)` | `aw_jobs_read({ref, view, offset, limit, for_ack: true})` | `jobs_read({ref, view, offset, limit})` credits the native consumer |
| Acknowledge a delivered prefix or finish a terminal node | `jobs_ack(key, AckNodeRequest { node, boundary })` | `aw_jobs_ack({ref, boundary, operation_key})` | `jobs_ack({ref, view, offset})` for Through, `jobs_ack({ref})` for Finish |
| Write text or EOF to a Process or interactive Graph node | `jobs_send(key, SendJobRequest::Process { target, input, rev })` | `aw_jobs_send({mode: "process", ref, input, operation_key})` | Process root only: `jobs_send({ref, input: {text}})` or `jobs_send({ref, input: {eof: true}})` |
| Cancel an exact Turn, a durable source, or a listed Process or Graph | `jobs_cancel(key, request)` | `aw_jobs_cancel` | `jobs_cancel({ref})` |
| Read subsequent Event facts | `events_read(request)` | `aw_events_read` | `events_read({subject, after, limit, wait_ms})` |
| Arrange future delivery | `events_subscribe(key, request)` | `aw_events_subscribe` | `events_subscribe({subject, enabled, once?})` for the calling Agent |
| Publish a custom Event | `events_publish(key, request)` | `aw_events_publish` | `events_publish({event, data?})` within the current Turn |

For example, use `--subagent-enabled --tools-allow harness,operations_get,jobs_get` to select those three tools and enable the funded child constructor. Add native tools by name to the same exact allowlist when needed. `harness` returns the private immutable revision. Pass it to `agent` to select it for a new child. Optional inspection names are `harnesses_list`, `harnesses_get`, and `harnesses_diff`. A host with an attached activator can also offer `harnesses_activate`. Each grant is independent.

A keyed model Control write may omit `operation_key`. The host derives it from the journaled invocation and includes it in the reply. An application that must recover after losing the whole reply should supply and retain its own stable key. A receipt establishes the original write's outcome. A Turn ref lets the caller inspect the resulting execution. Reuse the snapshot’s `version` as the next `after` to compare current state. Event reads take an immutable checkpoint. Start with `after: "now"` for future markers or `after: "earliest"` for retained history. Both return an empty page and a concrete `next` checkpoint. Persist that starting checkpoint before processing. For each subsequent page, commit its effects and `next` together. Reuse the last committed checkpoint after a disconnect. Reads recheck current visibility. A stale or expired checkpoint requires an explicit new baseline and reconciliation.

Finite Process and Graph roots publish `result` and `settled` Events. Use `events_subscribe` for future delivery from another source. For a previously listed Process or Graph, its `provenance.job` identifies the canonical issuing Turn and Job for an Event subject. For the calling Agent’s own fast background work, request its existing constructor `wake` when creating the job. The owner installs that continuation before the job can finish. A subscription opened after creation can miss an earlier completion. For an already issued ref, use `jobs_get` to inspect current state. The public model Jobs controls are `jobs_list`, `jobs_get`, `jobs_read`, `jobs_send`, `jobs_ack` and `jobs_cancel`.

The Rust shortcut `client.agent(&reference)` binds a ref without I/O. Its `get()`, `send(text, key)`, `harness()` and `use_harness(revision, expected_binding, key)` delegate to the same typed methods. Read the current binding before requesting activation. A conflict requires an explicit new decision. The Turn snapshot carries its immutable `admitted_harness`. The Agent snapshot carries `selected_harness`. Each reports `bound`, `unbound` or `unavailable` under current authority. An Agent snapshot also carries its execution state, branch queue depth, and current Turn coordinate when the caller can inspect the original Session queue. A Turn can have `activity.state == "waiting"` before admission. In that case `job.observation` is still null.

For a complete attached Rust call, `client.agent(&target).run(text, &key, RunWait::default())` sends once and follows the original Input through `operations.get`. A settled receipt identifies the exact Turn. `jobs.get` checks current authority before returning its observation. A positive read budget checks that the attachment can observe the target Turn before submitting. The returned `AgentRun` carries the submission, any observed Turn and its admission-time harness selection. A zero read budget returns the submission alone. After a disconnect, use `resume_run(&operation_ref, wait)` against the same origin and target. Retain both references and the key before submitting. The [client guide](../../crates/aw-client/README.md#submit-once-and-follow-the-original-turn) covers the read budget and partial outcomes.

### Migrating older model Tools

The opt-in `aw::model_management`, `model_effects`, `model_agent_control`
and `model_process_control` installers are no longer shipped. Do not map
old grants onto new names.

- Observe via `jobs_list`, `jobs_get`, `jobs_read`; request delivery with
  `events_subscribe`. A positive `jobs_read` offset is normal. Check for
  gaps or repeated bytes against the returned raw end, not encoded length.
  A tail read does not prove delivery of the prefix. Reading never ACKs;
  `jobs_ack` may release only proven output under its own authority.
- Use host `agent.inputs` operations for staged text, edits, deletion and
  explicit steer/interrupt. Use the plan's `inputs_rev` as `rev`, not the
  Agent revision. Only a blind append on the native or stdio plan API
  can omit it. A hold stops future Turns but permits draft changes.
  Closing freezes the plan. A hold neither releases an older pause nor
  cancels a Turn.
- Model `jobs_send` takes `input: {text}` for a new Agent submission
  (default ref `.`) or interactive Process stdin. Only a Process root
  takes `input: {eof: true}`. Process input needs the independent
  `process.input` grant. Optional `rev` compares before admission.
  No `mode`, Turn, Graph or Node writes. A submission is not a Turn
  start or a queue position. The host chooses scheduling.
- Attached Control's typed Agent queue and Process requests, including
  exact interactive nodes, are separate. Use `jobs_cancel` for supported
  exact targets. Neither operation grants arbitrary OS signals.

The Store upgrades Agent/Turn subscriptions on exclusive open. A pending
notification is **not** proof that the recipient lacks the Input: a lost
ACK can leave both records. If an older bridge overlaps an original
`jc_` queue item, inspect its original queue/Input facts. Do not resubmit
under the `edi_` ID. Closing a recipient disables live subscriptions
without rewriting historical rules or deleting accepted Inputs.

The Runtime sender on a queue-derived Input is an Actor address, not a login.
Cutover checks the original delivery and freezes the stable user recorded
by the matching security audit. Missing or ambiguous evidence, or an older
sidecar naming another user, stops activation. Preserve the Store and
inspect the original Queue, Input and audit records. Do not rename a user,
grant View or replay the Input to work around the refusal.

The same disclosure checks now govern reads, delivery, sharing and forks.
A recorded source only counts when its exact Agent dependency is present
in the manifest. A reader still needs current View there. For a wider
audience, the original source must cover that audience or the caller must
have Share. Without that exact dependency the fact stays private to its
audited user, even in a union with other readable sources.

## Wait for a source

A source registration returns a Job ref. Keep the operation key until you have recorded the ref. Use `operations.get` to recover a lost registration, `jobs.get` to inspect the Job, and `jobs.cancel` to cancel it. Terminal source Jobs publish `result` and `settled`. Read Events from a saved checkpoint for an index. Use a one-shot subscription for delivery to an Agent.

| What you need to wait for | Raw Control | Model | Attached Rust client / MCP |
|---|---|---|---|
| A UTC deadline | `alarm` | `alarm({at: "1893456000000", wake: true})` | `alarm` / `aw_alarm` |
| A regular file under the Agent’s scoped root | `fs.watch` | `fs_watch({path: "artifacts/out", until: "present", wake: true})` | `fs_watch` / `aw_fs_watch` |
| Changes in an existing directory | `fs.watch` | `fs_watch({path:"src", on:["create","modify","remove","rename"], recursive:true})` | `fs_watch` / `aw_fs_watch` |
| An Event a producer already publishes | `events.subscribe` | `events_subscribe({subject, once: true})` | `events_subscribe` / `aw_events_subscribe` |

The SDK and MCP constructors take an existing parent `turn` and an operation key. The host binds the principal and issuing Turn for model calls. Both constructors are opt-in model tools. With `wake: true`, an attached Agent with wake authority installs a one-shot delivery in the registration transaction, before the condition can settle. A foreground client can use `wake: false` (the default) and observe through Jobs or Events. The standing file watch’s `stream` field identifies its Event history. Buffered process output uses the separate `jobs_read` and `jobs_ack` tools.

**Alarms.** On a local durable host with a clock driver, `--tools-mode off --tools-allow alarm,jobs_get` gives the model the constructor and status lookup. The Queue driver can settle an alarm during an active Turn. A foreground stdio owner can settle one while waiting for its next request. Reattachment reconciles overdue alarms.

On a running Linux owner, `--server-control --server-control-register-alarm` lets a Rust client or selected MCP Work connection register an alarm on an existing Turn with `wake: false`. Save the registration key and issuing Agent before submitting. Recover the original Job ref via `operations.get`. With `--server-control-alarms`, read that ref through `jobs.get`, then pass the returned version as `after` to wait for the clock. MCP selects registration with `--mcp-register-alarm` and status with `--mcp-alarm KEY`. To cancel the selected alarm, the owner enables `jobs.cancel` in `--server-control-writes` and an MCP Work attachment selects it in `--mcp-writes`. Use the issued ref and a separate cancellation key. After reply loss, recover that receipt via `operations.get` and observe `cancelled` or `completed` through `jobs.get`. The original clock and Store handle this independently of model tool selection and inference. [Runnable Rust consumer](../../examples/sdk-client/README.md#resume-an-alarm-by-its-saved-key)

**Files.** On a local durable Linux host, select `--tools-mode read-only --tools-allow read,fs_watch`. Include `jobs_get` if the model needs to inspect the returned ref. The watcher tests the predicate when armed, including when the file already satisfies it. Supported predicates are `"present"`, `"absent"`, and `{"differs_from":"<lowercase SHA-256>"}`. The digest follows the scoped reader’s UTF-8 and size limits. Reattachment checks current state, so a change that reverses while the host is offline can go unseen.

**Continuous directory watches.** Select `on` for an ongoing stream. The filter accepts any nonempty set of `create`, `modify`, `remove`, and `rename`. `recursive` defaults to false. Paths in change records are relative to the watched directory. Use `path:"."` to watch the Agent’s scoped root. A recursive watch skips the runtime’s private state directory, including when it lives inside the project, so journal writes cannot produce further file Events. The native driver bounds each watch to 1,024 directories and 65,536 visible entries, with a per-directory listing limit of 16,384. Use `jobs.get` for lifecycle and `jobs.cancel` to end the watch.

The receipt includes `stream.subject` and `stream.after`. The latter is a checkpoint taken during registration. Pass both to `events.read`. Commit the index changes and the response’s `next` in one transaction. A keyed retry or `operations.get` recovers the same starting checkpoint. If an Agent also needs delivery, subscribe to the subject first, then drain from the saved checkpoint. A wake is a prompt to drain; it need not carry file names.

To register a directory watch on a running Linux owner, enable `--server-control --server-control-register-watch` and the native scoped `read` grant. Use `client.fs_watch(key, WatchFileRequest::new(turn, changes))` with an existing Turn of the issuing Agent. MCP Work can call `aw_fs_watch` when it selects `--mcp-register-watch`. This socket accepts the `on` form with `wake` omitted or false. The application can recover its Job and starting checkpoint through `operations.get` using the saved key. [Attached MCP registration](../../crates/aw-mcp/README.md#register-a-directory-watch-with-attached-work)

To replay an existing watch on a running Linux owner, start `aw agent` with `--server-control --server-control-watch-events` and the watch’s original read grant. Attach the Rust client to the saved Agent ref, recover the registration with `operations.get`, and pass the exact `stream.subject` and saved checkpoint to `events_read`. For MCP Inspect, give `aw mcp attach` the same Agent ref and `--mcp-watch "$WATCH_KEY"`. Its `aw_events_read` schema identifies that one subject. [SQLite consumer and reconnect commands](../../examples/sdk-client/README.md#drain-a-directory-watch-into-sqlite)

For watch status, pass the registration’s Job `ref` to `jobs_get`. A later read can supply its opaque `version` as `after`. To retire the watch, enable `--server-control-writes jobs.cancel`, save a separate operation key, then call `jobs_cancel` with the same Job ref. An attached MCP Work client also selects `--mcp-watch "$WATCH_KEY" --mcp-writes jobs.cancel`. Recover a lost cancellation reply through `operations.get` with the cancellation key, observe settlement with `jobs.get`, and drain retained changes from the application’s saved Event checkpoint. [Worked example](../../examples/sdk-client/README.md#observe-and-retire-a-directory-watch)

To deliver future changes to the issuing Agent on the foreground Linux owner, include `events.subscribe` in `--server-control-writes` alongside `--server-control-watch-events`. Call `client.events_subscribe` with a saved key, the exact `stream.subject`, the bound Agent as `recipient_ref`, and `enabled: true`. Set `once: true` to consume one occurrence. The receipt identifies the subscription generation. The owner records the Event ID on the recipient's durable input without file names or an automatic model Turn. To withdraw, send `enabled: false` with a new key. Recover either update through `operations.get`. The application continues to drain its own checkpoint across withdrawal and reconnect. [Runnable Rust example](../../examples/sdk-client/README.md#deliver-future-changes-to-the-issuing-agent)

For an authorized reader, `EventFact.data` carries one observed change, such as `{"kind":"rename","from":"old.rs","to":"new.rs"}`. A reader needs the original caller, Agent, and matching live read grant for path details. An exact stream read whose details are withheld returns `authorization_unavailable` and preserves its checkpoint. Broad subscriptions deliver occurrence markers. Reattachment and gaps in filesystem coverage produce `{"kind":"rescan_required"}` on that same subject, regardless of the filter. Reconcile current files on that record or an expired history checkpoint. Notifications can coalesce. The stream carries names and change kinds. Read the file under its scoped grant for its current contents. A permanent loss of the source settles the Job as `failed`. A long-lived consumer can observe the Job’s `settled` subject or call `jobs.get` with its last version and a bounded wait. An empty change page only means that the read found no matching occurrences. For a standing watch, `wake: true` requests delivery on settlement. Subscribe to `stream.subject` for change notifications.

For a new Histate index, register the watch first, scan the directory, then replay from the registration checkpoint. Treat changes as candidates to reconcile against current files so that duplicate observations are safe. If the checkpoint expires, capture a new `after:"now"` checkpoint on the same subject before starting the replacement scan. The Store’s logical replay window covers the last seven days and at least the newest 65,536 Events across the Store. The underlying SQLite journal and file-change detail grow with recorded activity. The [durable changes example](../../examples/sdk-client/README.md#drain-a-directory-watch-into-sqlite) demonstrates the application transaction, process restart, and explicit recovery after retention expires.

**Schedules and external runs.** Use the producer’s Event subject. A pipeline schedule defined with `aw schedule define --event-agent <canonical-agent>` returns an `event_subject`. The `aw schedule run-due` driver records a marker for each occurrence, including overlap skips. For a CI run, the integration publishes its own completion Event after verifying the run and attempt.

## Create a private child on the running owner

Select `agents.create` in the Linux owner's `--server-control-writes`. Persist `client.operation_ref(&key)` before calling `client.agents().create(&key, AgentSpec::new("Reviewer"))`. After a lost reply, attach again to the saved parent origin and call `client.agents().recover_create(&original)`. The applied receipt gives the published Agent ref. A selected MCP Work client uses `aw_agents_create` and reads the same receipt through `aw_operations_get`. This constructor starts an idle worker with an empty history. Child Turn observation and funded delegation require their own grants. [Runnable Rust and MCP example](../../examples/sdk-client/README.md#create-and-recover-a-private-child)

To supply an initial Input, select `--server-control-create-task` on the owner and set `spec.task`. Recover the child and Input through the original creation receipt after a lost reply. A socket offering `--server-control-child-turns` can select the exact Turn as soon as the journal admits that Input. Call `Client::into_control_for_creation(&parent, &key)`, bind the published child, and call `resume_run` with the saved creation operation ref. A running observation has no final answer. For a conditional wait, call `jobs_get` on the selected Turn to obtain a snapshot version, then pass that version as `after` on the same Turn. [Rust attachment](../../crates/aw-client/README.md#create-an-agent-through-its-original-owner) · [MCP attachment](../../crates/aw-mcp/README.md#create-a-private-agent-on-the-running-owner)

For the native `Agents::create` API and stdio `agent_create`, keep the
original caller, origin Agent, request ID and arguments across reconnects.
This also applies without an initial task: a retry returns the current
authorized snapshot of the original Agent, not a second child. A request
ID cannot switch between task and taskless creation. Publication does not
prove a live worker or a completed Turn. Use `create_keyed` for a Control
operation receipt. Older taskless calls that recorded no ID cannot be
recovered this way; inspect the original Agent list before retrying.

## Retry an Agent state change

For `agent_edit`, `agent_admission` and `agent_access_set` on stock
stdio, retain the request ID, origin Agent and literal arguments.
In Rust, use `service.agents().change_keyed(context, id, reference, change)`
with `aw_host::service::AgentStateChange`. Each operation binds its ID
for the authenticated caller, including when nothing changed. Do not
switch between `.` and an explicit ref or add a revision on retry.

A replay returns the current authorized snapshot, not the old requested
state. A lost hold cannot undo a later open. If access has been withdrawn,
`None` (stdio `prior_invocation`) acknowledges the change without details.
This is not a Control operation key. Unkeyed native methods and Control
CAS requests do not gain replay receipts; reread before making another
change.

For stock stdio `agent_close` or Rust `Agents::close_keyed`, keep the
same ID, origin, literal target and optional revision. The receipt records
**admission**, not cancellation or settlement. A retry can report
`closing` without contacting the controller, even if the first call lost
its reply or failed after admission. Inspect the original owner and
outstanding work before asking it to finish. Only `closed` is terminal.
A Rust runtime must opt in via `AgentCloseRuntime::supports_keyed_close`
for the same Store. Existing unkeyed ports provide no replay guarantee.

### Staged Input retries

For full-plan `Inputs` calls and stock stdio `agent_inputs_*`, retain the
same caller, origin, ID, literal target (`.` is distinct from an explicit
Agent ref), selection and plan revision. Both origin and target need
current View. A retry reads the current plan. An older unbound receipt
cannot prove the origin or spelling: inspect instead of changing the ID.
Attached Control's keyed methods still return the original compact receipt.

Implement `InputOwner::binding` with `InputOwnerBinding::new`, borrowing
the live owner's Store, principal, Session, branch, site and writer epoch.
Send publishes before rereading unselected drafts. A failed read does not
withdraw an accepted steer. Check the original facts; acceptance is not
delivery or Turn completion.

## Select a new Agent’s first revision

A native embedding can call `service.harnesses().prepare_native(context, key, definition, &inventory)` to publish and resolve one exact candidate. `prepared()` is local custody only. `portable_receipt()` reports the original publication and current missing pins or readiness; it cannot be used to install code. Attached/MCP `harnesses.prepare` remains a metadata-only operation.

On the running Linux owner, enable `--server-control --server-control-writes harnesses.prepare,agents.create --server-control-create-harness --server-control-create-task`. Check `client.supports_create_harness()` before selecting a candidate. Preparation and creation use separate keys at the same parent. Persist both operation refs before sending their calls.

```rust
let prepare_op = client.operation_ref(&prepare_key);
let create_op = client.operation_ref(&create_key);
// Persist prepare_op and create_op with the workflow.
let candidate = client.harnesses().prepare(&prepare_key, definition).await?;
let mut spec = aw_client::AgentSpec::new("Reviewer").harness(candidate.revision().clone());
spec.task = Some("Review this change".into());
let creation = client.agents().create(&create_key, spec).await?;
```

If you saved a candidate digest but lost its revision ref, enable `--server-control-harness-list`. On an attached MCP Harness connection, call `aw_harnesses_list` with `{"limit":32}` and match the digest in the returned `candidates`. Resume with `{"limit":32,"after":"<next_after>"}` at the same parent until `next_after` is null. Rust accepts the same cursor after reconnect. Each row carries the revision and digest. To recover a particular preparation receipt, call `operations.get` with its original key.

For a review before creation, enable `--server-control-harness-reads`. Read the original and derived definitions, then call `harnesses_diff` with their exact revision refs. The stock example changes the `instructions` and `tools` fields on the same Toolset component. The diff lists both fields and an empty component-change list. Inspect the derived definition and pass its revision to `AgentSpec::harness`. Attached MCP offers the two reads on `--mcp-profile harness`, including with `--mcp-writes none`. [Runnable reviewer](../../examples/sdk-client/README.md#select-a-prepared-harness-for-a-private-child)

On reconnect to the same trusted host, caller and origin, `client.harnesses().recover_prepare(&prepare_op)` and `client.agents().recover_create(&create_op)` each perform one receipt lookup. An applied creation identifies the published child. The recovered handle can bind that child even if the original create response was lost. The stock parent socket accepts the initial Input in `spec.task` and uses the creation key for its receipt. The creation operation’s `initial_input` holds the visible Queue receipt for the task supplied at creation. Once the Input settles, that receipt identifies its exact child Turn. On the bound child, `resume_run(&create_op, wait)` follows the original Input even after later work. If a manager edits the pending Input, the Queue stores a new payload, even for identical text. The creation key still identifies the child and omits the replacement Input.

For a follow-up, enable `agents.send` and `--server-control-child-send` on the parent. Use `Client::into_control_for_child(&parent, &create_key, None)`, select the returned child with `selected_child_agent()`, and send the Input under a fresh key. The send operation ref retains the parent origin. Recover its Queue receipt with `operations.get` under the send key. On a read-capable socket, pass `Some(&send_key)` to the same constructor after settlement. Call `resume_run(&send_op, wait)` on the selected child to recover its exact Turn and admitted harness. [Stock Rust and MCP workflow](../../examples/sdk-client/README.md#send-a-follow-up-to-the-same-child)

MCP `aw_agents_create` uses the same `harness_revision` parameter and original operation key. A task-less create does not drive a Turn. With no explicit revision, the concrete creator uses its configured default (or its legacy fixed configuration), never the current Agent’s active revision. The stock child uses `aw.cli / created-agent / fixed-v1` for its Context, Strategy, Route and Toolset. Set `HarnessDefinition.tools` to choose the names the model may call within that Toolset. Omission inherits the host selection, `[]` declares no tools, and `["read"]` declares only `read` when the child can use it. The host checks its grants and each tool’s availability. The child’s provider, Tool budget and 64-child/depth-8 envelope still apply. [Choose tools from Rust or MCP](../../examples/sdk-client/README.md#choose-the-childs-tools)

To use an external MCP tool on a private child, the owner supplies the endpoint, an explicit `--mcp-allow SERVER:TOOL` grant, and `--server-control-child-mcp CREATE_KEY`. The application selects `mcp__SERVER__TOOL` in the same `tools` list and creates the child under that key. A native embedder can use `aw_mcp::prepare_tools` on its transport runtime and install those handles on the receiving Agent before harness adoption. Keep that runtime running while the handles are in use. [Stock owner example](../../examples/sdk-client/README.md#give-one-child-an-external-mcp-tool)

To offer a registered instruction file to attached authors, start the owner with `--server-control-skill NAME` and the `harnesses.prepare` write. Select it with `changes.append_skill` when deriving a private candidate. The owner copies the registered text into the revision. The application chooses the name, saves the preparation key and selects the resulting revision for its child. A saved revision can be recovered after the file changes or the name is withdrawn. The local path stays with the owner. [Rust and MCP example](../../examples/sdk-client/README.md#select-a-registered-skill-for-one-child)

When updating an existing Rust `HarnessDefinition` struct literal, add `tools: None` to preserve its behavior. The serialized definition then has the same bytes and digest. Pass a `DeriveHarnessRequest` directly to the Rust `prepare` method, or use `HarnessSpec::Derived(Box::new(request))` when constructing the enum explicitly. On MCP, the input schema for `aw_harnesses_prepare` advertises the optional field.

A creator that does not support exact initial selection refuses before publication. Read `operations.get` if the key had already been used. Publication, worker readiness and Turn admission are distinct. If an opted-in worker cannot install the exact candidate, inspect `operations.get` with the same key: the child and an unclaimed initial Input may already exist. Never create another child to compensate for a lost response. The Turn snapshot’s `admitted_harness` identifies the selected revision at admission. [Stock Linux workflow](../../examples/sdk-client/README.md#select-a-prepared-harness-for-a-private-child)

On the running Linux owner, `Client::into_control_for_child_observation(&parent, &create_key)` verifies the private publication. Use `observed_child_agent()` for the target. The existing `agent(&child).harness()` returns its current visible binding, and `jobs_get` or `watch_job` reads the Agent snapshot with activity. Each read uses current authority and can run before the first Input. [Read-only Rust and MCP workflow](../../examples/sdk-client/README.md#observe-a-private-child-agent)

For a replacement, select a created child with `Client::into_control_for_child_harness(&parent, &create_key)`. Take the child ref from `selected_harness_agent()` and call `agent(&child).use_harness(revision, expected_binding, activation_key)`. A separately authorized Turn read gives the historical binding revision. A successful activation receipt gives the new version. Save the activation operation ref at the parent before sending. On reconnect, `operation_receipt(&saved)` recovers it through `operations.get`. Attached MCP uses a Harness connection with the same creation key and an explicit activation write. [Runnable example](../../examples/sdk-client/README.md#change-the-same-child-between-turns)

For an already-bound Agent, `ActivationRequest::next_turn(agent, revision, expected_binding)` builds the existing CAS request. Pass it and the original operation key to the [native activator](../../examples/sdk-host/src/native_harness.rs) or `client.harnesses_activate`. It does not fetch a newer binding, attach experiment evidence or retry. Both `aw_client` and `aw_host` (with `service` or `harness`) export these same request types.

To watch without submitting work, call `client.watch_job(agent_or_turn, max_calls, wait_ms)?` and pull with `next().await?`. The initial snapshot and every comparison each consume one call. A stale cursor is returned once, never silently reset. Exhaustion means stop observing, not that the Turn finished. See the [client guide](../../crates/aw-client/README.md).

### Run a child under the parent’s delegation budget

On the native single-user CLI, use `--subagent-enabled --tools-allow harness` to let the parent model prepare a private revision and pass it to `agent` in `harness_revision`. Use `--subagent-tools off` for a model-only child and `--subagent-max-model-attempts 1` to allow one child provider attempt. The parent’s Tool call owns the allocation. The child’s original journal records its selected revision, account, payer and inference executor.

For a live child, a foreground replay of the original Tool call resolves the first child Input and its authorized Turn result. If the original result cannot be proven, replay reports the child’s current status. Keep the call identity, parent Turn and child reference if the application needs to correlate a later read. Read the delegation counters and original relation with `aw subagent list --output-json`. An embedding that drives an owner-delegated child calls `SessionHandle::start_delegated_invocation` before dispatch. It records the provider intent, reserves the original allocation’s model attempt and consumes any claimed continuation in one transaction. [Runnable consumer](../../examples/sdk-client/README.md#select-a-harness-for-an-owner-funded-child)

### Coordinate child work

Each separately submitted Input needs one stable key. To chain two child runs, observe the first Input's settled Turn, read its authorized answer through `jobs.get`, then submit that answer as part of the second Input. Before sending, commit the source child’s exact Input and Turn identity together with the application’s decision, the original parent origin and the full keyed `agents.send` request for the second child. If the reply is lost, look up the send key with `operations.get` at that parent. Use the second child’s creation key and the saved send key to read its exact Turn. [Runnable two-child handoff](../../examples/sdk-client/README.md#recover-a-handoff-between-two-children)

The stock coordinator reads `system.describe` limits before saving a decision. It sends a complete answer verbatim when the destination accepts it. For text the destination cannot carry directly, blank text or a collision with the application’s marker, it uses a labelled JSON string. A direct send and an initial task accept different control characters. The coordinator checks the final UTF-8 size and refuses an oversized handoff before saving or submitting it. Replay reads the original saved request. [Text representation and examples](../../examples/sdk-client/README.md#recover-a-handoff-between-two-children)

When the decision depends on the reviewer’s selected harness, read the destination’s Agent snapshot through its creation key. On the stock Linux owner this requires `--server-control-child-agents`. Save `value.selected_harness.binding` and set the send’s `expected_revision` to `value.agent.revision` from **the same snapshot**. A fresh send checks the Agent revision when it enters the queue. If another client changes the harness and then restores the same revision, the saved precondition still detects the change. A stale send can return `conflict/unknown`. Inspect the original key before making another decision.

Queue acceptance can precede Turn admission. Before using a settled review, compare its `admitted_harness.binding` with the saved binding, including the child ref, harness revision, digest and binding revision. A mismatch leaves the original Turn available for inspection. A subsequent change to the child’s live binding has no bearing on a Turn already admitted under the saved binding. [Stock reviewer binding example](../../examples/sdk-client/README.md#recover-a-handoff-between-two-children)

When the destination can be created after the source settles, put the complete answer in the new child's `task`. Checkpoint the source Input and Turn with the parent origin, creation key, title, task and selected harness revision before calling `agents.create`. After a lost reply, read the creation key at that parent. An applied receipt identifies the child and, under current authority, its original `initial_input`. If that Input is still pending after shutdown, replay the saved creation on an owner authorized for the task and revision. The creation can wake its original, unedited Input when it is next in the queue. Observe the Turn with just the creation key. [Runnable sibling handoff](../../examples/sdk-client/README.md#recover-siblings-sharing-a-tool-root)

For a taskless destination that must survive an owner restart before submission, also save its original creation request and publication ID. On reopening the same parent Session, look up the send key first. If lookup returns no send receipt, verify the original child ref and publication ID, replay that child's exact `agents.create` request to start its worker, and send the saved Input. An already settled send needs only receipt and Turn reads. The stock consumer selects reactivation when it saves the handoff.

If the send receipt is already `pending`, the owner has accepted the Input. Its `request_id` is stable and the pending receipt has no Turn ID. The coordinator's `--inspect` reads the saved send key once at the original parent and returns the current receipt, including on a read-only reopen. Replaying the original taskless creation restores the child worker. Ordinary send replay reports the same Input. To run the pending Input, call `Client::into_control_for_child_resume(&parent, &creation_key, &send_key)` on an owner offering `control-child-resume`, then submit the saved target, key, text and original optional revision through that connection. MCP Work makes the same selection with `--mcp-child CREATE_KEY --mcp-resume-pending SEND_KEY --mcp-writes agents.send`. Attaching only selects the Input. On the subsequent call the worker can claim the original, unedited Input when it is next in the mailbox. Use `operations.get` to track it through settlement. A separately planned fresh send can still wake the worker to process eligible Inputs in normal order. [Running example](../../examples/sdk-client/README.md#recover-a-handoff-between-two-children)

At the Store boundary, holding admission stops future Turns but still allows authorized edits to a pending Queue item. Once the recipient Agent starts closing, `actor_queue_update` and the legacy model update cannot replace its payload. The existing receipt remains inspectable; an owner can still explicitly delete an unclaimed item. Queue retirement commits the receipt before unlinking its ciphertext. If cleanup fails, check `actor_queue_fact`; after restoring the original vault, use the owner’s bounded `actor_reclaim_retired_custody` rather than repeating the disposition.

For the legacy model Queue disposition, the Store requires the original successful enqueue Tool receipt, current Dispatching Input and exact Pending revision before opening the vault. An authorized delete commits both `Deleted` and the per-Turn disposition before unlinking ciphertext. A cleanup error is not permission for another model write: inspect the Queue fact and use the owner sweep, not a repeated delete.

The sweep checks the Session owner, current writer and queue/notice ledger before opening the vault. With nothing left to reclaim it returns zero counts without needing a key. If a retired reference still needs inspection and the vault material is missing, restore it and retry the sweep; missing custody is not evidence that the file was already removed.

`actor_notice_prepare` checks the writer, branch, request ID, sender sequence and capacity before it opens the vault. A successful `Prepared` receipt records custody only; `Accepted` requires a separate Runtime mailbox receipt. Restoring a missing vault does not deliver a Notice.

A private Notice read is not an ACK. If `actor_notice_ack_read` returns an I/O error, inspect `actor_notice_fact` before retrying. `Read` at the next revision means the ACK committed, not that its encrypted file was removed. Restore the original vault and use `actor_reclaim_retired_custody` for cleanup. An `Unknown` Notice retains its own file pending inspection; neither recovery step redelivers it.

Direct Queue enqueue checks the current writer, recipient, requested revision and queue admission before writing new ciphertext. `actor_queue_update` checks the exact pending revision before opening the existing vault. With the key offline, a stale edit still conflicts; an otherwise valid edit cannot replace the payload until the original vault is available.

A Queue claim opens the existing vault only for a selected Input. An empty mailbox needs no key. If another driver holds the execution root, the Input stays pending; releasing that root does not grant access to its ciphertext. If the key is missing at claim time, the claim and root reservation do not commit. Restore the original material before trying to claim that pending Input again. This is not permission to replay an already claimed Input.

`SessionStore::reconcile_native_turn` and `reconcile_source_turn` can commit an original Input and Queue disposition before returning an error from ciphertext cleanup. Inspect the original facts first. After restoring the original vault, exact reconciliation can finish the missed unlink without repeating the Turn. A changed Agent revision wakes local status readers on commit, independently of cleanup.

A SQLite backup retains draft IDs and revisions, not their encrypted text. With the vault unavailable, `host_inputs_list` can still identify the saved drafts; reading the text or adding another draft requires the original master key and items. Listing an empty plan does not initialize a vault.

For same-Turn steer or interrupt, `AuthoritySteerRequest::canonical_target` must name the running Turn on the requested Session and branch. The Store checks the target and Agent lifecycle at preparation and again at acceptance. Holding admission permits same-Turn control; once close begins, neither new steer custody nor acceptance of a prepared steer is allowed. Inspect and settle earlier receipts separately. A refused preparation does not open the vault when the target or authority check fails. If the Turn has settled, inspect the original receipt; a `Prepared` receipt neither proves delivery nor authorizes sending the text to the next Turn. `authority_steer_finalize_turn` records `Applied` once, and only for a currently `Accepted` receipt with a matching journal segment. It does not reconcile `Unknown`. The host-only `authority_steer_payload` read needs the exact current `Accepted` receipt, its active writer and the original encrypted vault. A saved copy cannot read the text after `Applied` or `Unknown`.

New steer requests share a 4,096-record audit limit per Session. Preparation can return `Error::Limit` before the audit is full: each `Prepared` request still needs room for up to two more records, and each `Accepted` request needs one. Rejecting a prepared request can release unused capacity; it does not erase its records.

Actor Control has a separate 8,192-record limit per Session. A new Control needs three available records: `Prepared`, the outcome, and an explicit inspection if the outcome is `Unknown`. While a Control needs inspection, another Control cannot take its place. Inspection records what the owner observed; it does not resend the Control or prove its effect.

Reopening a read-only browser Agent view finds the child’s committed history in the original Store.

A host can submit work to several Control-created children at once. Within one Store, the native bound workers serialize ordinary Turns that share the same tool root. Execution order across sibling queues is unspecified. While one child holds that root, a sibling’s original Input stays `pending` with no Turn assigned. Keep the send key and the creation key (only the creation key for an initial task). Read `operations.get` while the Input waits. Once the journal admits the Input, a child Turn attachment can use `jobs.get` during execution. For a follow-up, use `Client::into_control_for_child(&parent, &creation_key, Some(&send_key))`. The same keys and Turn ref continue to work after settlement.

To cancel an admitted private child Turn, select `jobs.cancel` and `--server-control-child-cancel` on the owner. Call `Client::into_control_for_child_cancel(&parent, &creation_key, send_key.as_ref())`. For the initial task, pass `None`. Use the exact `selected_child_cancel_turn()` as the target of `jobs_cancel` and save a new cancellation key before sending. Recover it at the parent with `operations.get`. The original Actor checks the queued Input before signaling, so a retry during a later Turn can recover the original cancellation without interrupting that later Turn. [Attached MCP commands](../../crates/aw-mcp/README.md#cancel-an-admitted-private-child-turn)

On graceful owner shutdown, an admitted Turn can finish while an unclaimed sibling stays pending. Reopen the same parent read-only to inspect both receipts. To run the pending original task, enable task-bearing creation and replay its original key and spec. The creation wake can claim the original, unedited Input when normal queue ordering selects it. An independent wake can drain other eligible Inputs. [Stock sibling workflow](../../examples/sdk-client/test_owner_siblings.py)

An ordinary child needs the shared root to be free before its Turn can begin. If the parent Turn holds that root, return from the Turn and observe the child from the SDK or a later Turn. A model-only delegated child can run alongside its parent when the Store verifies the original delegation. An interrupted Run or an unresolved effect still requires inspection. This also applies to an Input already accepted by an earlier binary that failed to start its Turn. [Journal admission](../../crates/aw-store/src/journal.rs) · [Queue driver](../../src/agent_lifecycle/driver.rs)

## Try the native Context and Strategy recipes

- Give `RecentPinnedContext` the exact ordered evidence refs and a budget for UTF-8 attachment bodies. It considers the newest occurrence first and skips oversized bodies by default. Call `recipe.with_prefixes()` to keep the longest nonblank UTF-8 prefix that fits when an exact source match exceeds the remaining budget. The recipe charges the bytes kept. If a character would cross the limit, older occurrences can use the spare bytes. Both modes return retained occurrences in the owner's capture order. A successful admission consumes or discards every captured occurrence. [Runnable pinned-context example](../../examples/sdk-context/examples/recent_pinned.rs)
- [Plan/work/review](../../crates/aw-host/examples/plan_work_review.rs): run `cargo run --locked -p aw-host --features pipeline-strategy --example plan_work_review -- 3 'Fix scrolling'`. The caller explicitly approves the plan and reviews the formatted bullet before emission. Each credit advances the original admitted pipeline; it does not approve a gate. This local example uses in-memory SQLite and deterministic work, not a paid Agent or delegated child.
- [Reviewer and planner](../../examples/sdk-client/README.md#select-a-harness-for-an-owner-funded-child). The application supplies each child's name, instructions and task through the ordinary harness and Agent constructors. It decides how to use the answer. The host enforces tool, disclosure and spending authority.

### Explain which one-shot attachments a Turn used

Inside a native `ContextProgram::project` callback, pass its `ContextInput` to the recipe once. Use the attachment's `node_id` to distinguish repeated occurrences of one artifact. Whole bodies yield `Selected`. With prefixes enabled, `SelectedPrefix(prefix)` gives the exact byte count and `prefix.text(&block.text)?` borrows the retained text. Skips yield `SourceMismatch` or `OverBudget { remaining_bytes }`. The borrowed block supplies the artifact ID, body and ordered source references under the original capture's authority.

```rust
let mut decisions = Vec::with_capacity(input.blocks().len());
let projection = recipe.project_with(input, |block, decision| {
    decisions.push((block.node_id.clone(), decision));
})?;
```

Return the projection to the Agent. The callback describes a proposal. Admission rechecks the capture and current authority. For a settled Turn, an authorized ContextFlow plan selecting its source node carries `one_prompt_context` in that node's evidence. Current admissions retain artifact order, repetitions, admitted text, source references and any strict byte prefix. Legacy membership alone cannot establish order or repetitions. Preparing a plan persists it and needs target-write and source permissions. Read a saved plan with `SessionStore::context_plan(actor, &plan_id)` under current grants.

The example compares the admitted items with the messages the fixture provider received. One Turn selects the same status note twice, once as a seven-byte heading and once in full. Only the shortened occurrence records `prefix_bytes` for that note. Both carry its original source references. The application keeps its own discard reasons. A later reader of the Turn sees the admitted evidence. Run `cargo run --locked --offline -p aw-context-example --example recent_pinned`. [Example source](../../examples/sdk-context/examples/recent_pinned.rs)

## Pin the Provider behind a native Route

A native Extension can stage a local adapter with `stage.provider(id, version, Arc::new(adapter))`. Publication does not add an account. A definition snapshot lists names and pins; only the trusted `ExtensionRegistry` owner can call `bind_provider(&handle, &accounts, descriptor)`. Binding uses the existing `ProviderAccounts::register_versioned` checks; selecting an Actor, account and model is still separate. Revoking an account invalidates its selections, not the definition. See the [local SDK consumer](../../examples/sdk-host/src/main.rs).

An Agent built with `Agent::builder_from_selection` keeps that account registration for shorthand prompts. `set_model` can select another model already allowed by the same registration; it does not publish a grant. Rebinding the same account ID does not retarget this Agent. To use the replacement, select it explicitly.

A trusted host that already owns the adapter can also register it on its existing `ProviderAccounts` pool:

```rust
accounts.register_versioned(account, provider, ProviderComponent {
    owner: "example.native".into(),
    id: "local-adapter".into(),
    version: ComponentVersion::new("adapter-v1", 1)?,
})?;
```

Declare `Provider / example.native / local-adapter / adapter-v1 / 1` as a
**direct dependency of the Route**. Pass the usual authorized `ProviderSelection`
from `accounts.select` to `resolver.route`. A pin identifies the adapter, not an
account grant or the model behind an alias. Preparation makes no provider call.
Routes without a Provider dependency still accept unversioned registrations.

To inspect recorded model facts, use `aw_host::harness::inference::inspect(&bound_agent, &selection, &request)`. `Ok(None)` means the selected adapter does not implement the facet; `Unknown` means it implements the facet but cannot attest a particular revision. Requesting an exact pin never falls back to an alias. This native call neither contacts a provider nor authorizes or pins a later invocation.

## Pin a Tool in a native Toolset

Register the implementation on the original `AgentBuilder`:

```rust
let builder = builder.versioned_tool(counter, ComponentVersion::new("counter-v1", 1)?);
```

In the harness graph, make `Tool / trusted-host / increment / counter-v1 / 1`
(the Tool's registered name is `increment`) a direct dependency of the Toolset.
Select `increment` with the Agent's `ToolBindingAuthority::select_tools` and pass
that selection to `resolver.toolset`. Checked preparation rejects a missing,
unversioned or differently pinned dependency. It doesn't invoke the Tool or
change grants. Ordinary Toolsets need not declare individual pins; other
selected members are not inferred as graph dependencies.

## Share compatible State across native harness revisions

Two independently bound Agents can share a counter in one process. Register the
**same** `Arc<publication::Publisher<u64>>` under the same `StateContract`
(owner, namespace, key, `SharedService` scope, schema and semantics). Declare the
State as a direct dependency of each selected Toolset. Each Agent needs its own
Write grant and `PreparedHarness::bind_state_writer`; never copy a writer from
one Agent to the other. Inside the admitted Tool, `NativeToolWrite::snapshot`
then `replace` publishes only against that exact base. A stale base conflicts;
it is not permission to retry a journaled Write.

The [two-revision fixture](../../tests/host_control/state_coexistence.rs) uses
distinct physical Tool roots; sharing State does not relax the journal's root
exclusion. R1 parks its ToolResult after publication. R2 advances the counter;
`jobs.cancel` on R1's exact Turn releases its continuation without undoing
either Write or the recorded model usage. The Turn is `Cancelled`, but its
Queue entry stays `Accepted` pending inspection of the entered Write. The same
inspection boundary applies to an interrupted Write that lost the snapshot CAS.

This is not concurrent replacement on one Agent: a State-bearing rebind must
drain admitted work. A matching contract cannot recover a lost publisher on
cold reopen.

## Compare two native revisions without activating either

Use `aw_host::harness::evaluation::paired` for an offline comparison. Unlike
live State coexistence, give **each trial its own publisher**, initialized from
the same authorized start value. Isolate its Agent, history, grants and Tool
root too. Never lend the production writer to a trial.

1. Pin an `ExperimentSpec` (baseline binding, candidate, case set/partition,
   initial evidence, model target, independent evaluator, limits). Keep case
   labels with the judge; send only the task. Alternate arm order and reserve
   the trial's worst-case allowance from **one shared budget before send**.
2. On a persistent `Control` bound to `run.origin`, call `submit_trial(&run,
   &spec, case_index, arm, repetition, &target, task_text)`. The first accepted
   send establishes the spec digest. Each accepted send records its slot in
   the **same transaction** as the original Queue entry. The input owner still
   controls execution. A slot is not evidence that the intended pin ran.
3. After a lost reply or restart, call `trial_members(&run)` from the same
   caller and origin. It lists retained admissions in order, with their slot,
   spec digest, send key, target and current Queue receipt; it never wakes an
   Agent. Every member requires current target View or the list is refused.
   Empty means no retained membership: not a completed empty experiment or an
   invitation to retry. The run key is a native group locator, **not** a
   published `experiments.compare` operation receipt. An ordinary keyed send is
   still valid for manual reporting, but cannot be retroactively enrolled.
   Recovery reads never route or wake a worker. Concurrent explicit sends
   retain the ordinary Queue owner's wake-hint behavior.
4. For a `Settled` slot, call `settled_member(&run, &spec, &member, task_text)`.
   It joins membership to the exact Turn in the roster's Store generation. If
   that generation changed, discard the partial report and read a fresh roster.
   For a manually associated send, `settled_trial` remains a lower-level read
   that does **not** attest membership. Both check the original and consumed task,
   exact settled Input, terminal Turn, historical harness binding and actor /
   account / executor / model. Invocation counts describe journaled attempts
   on this Turn, **not** a bill or Agent-wide total. Missing metadata stays
   unknown. No retained invocation yields `None`, not zero. This bounded native
   read refuses origin or target sessions with more than 8,192 audit entries.
5. Pass those facts and currently released scorer cases as `RecordedTrial`s to
   `provisional_report`. The report retains **all requested slots** (up to 256
   total); its mean is over scored answers only. A missing slot has no invented
   terminal outcome. A terminal Turn need not have a score. Incomplete coverage
   or a missing usage summary withholds the arm total, not the original receipts.
   Rebuilding reads evidence and runs the scorer; it does not submit work.

To request a stop, call `cancel_trial(&run, &spec, case_index, arm, repetition)`.
The original cancellation owner must match the member's **Actor Input request
as well as its Turn** and recheck current Control for new delivery. A Store
restore between membership lookup and Control admission invalidates that
preparation, even if a textual Turn or Queue ID reappears. A pending send has
no Turn to cancel. A missing owner is not permission to start one;
`Applied` is not settlement. Look up `trial_cancel_key(&member.send_key)` with
`operations.get` for the original control receipt. This stops at most one
existing trial, not future submissions to the group. Recovery stores no
prompts, case labels, State writers, scores or second copy of Queue status.
The membership payload is private to the Store read path, not omitted from a
full SQLite backup. Security audit records the action, actor, origin and time,
not the slot data. This recipe is local reopen, not portable export/restore.

The [offline fixture](../../tests/host_control/state_coexistence/paired.rs)
shows a two-case comparison. The candidate's instruction changes the first
answer from `published 1` to `receipt: published 1`. The independent judge
scores that case for each arm; the candidate fails on case two and the budget
refuses the last baseline send. Neither is scored. A cold observer rebuilds
the report from durable membership plus the separately released spec and cases;
no in-memory dispatch list survives. An edit that changes a pending task before
claim makes the settled Input ineligible for scoring, not a different member.

This is a trusted native host recipe, not an experiment service. The host owns
case release, isolation and budgeting. A Turn receipt is not proof that a caller
followed the recipe. No wire endpoint, immutable model attestation, sealed
report, promotion or activation authority is implied.

## Install a compiled-in Extension and select a Hook

Implement `aw_agent_core::Extension` for the installed unit and `aw_agent_core::Hook` for an in-flight callback. The [example author](../../examples/rust-extension/src/lib.rs) returns a `HookKey<ExamplePolicy>` from `register`. The [host](../../examples/sdk-host/src/main.rs) makes two separate choices:

```rust
let key = registry.install("example-policy", "v1", Some(0), &PolicyExtension)?;
let builder = builder.shared_hook(registry.snapshot()?.hook(&key)?);
```

The first line checks the selected native ID and revision and stages the unit's definitions in one root publication (`Some(0)` is the expected root generation). The second selects the exact callback for one Agent. The revision is a trusted publisher label, not code attestation or a per-Agent grant.

### Migrate Agent and Runtime Hooks

The Rust callback trait is `Hook`, not `Extension`. Change callback
implementations and `Arc<dyn Hook>` bounds accordingly. Replace builder
`.extension(...)` / `.shared_extension(...)` with `.hook(...)` /
`.shared_hook(...)`. On an existing Agent, use `register_host_hook` and
`registered_hook_names`. The 32-callback bound is `limits::MAX_AGENT_HOOKS`.
The installed unit still uses `ExtensionRegistry::install`; installing a
unit never attaches its Hooks by itself.

An Agent Hook intercepts work in flight. Select `HookStage::Context` for
`HookEvent::Prompt` (the ABI 2/3 Prompt names are unchanged), `Step` for
an auxiliary decision and `Tool` for proposals or result projections.
By default a native Hook selects those three stages. Opt into `Turn` or
`Input` in `wants_stage` to gate initial admission before Context. Turn
gets provenance, Input also gets the original text. Neither gets Tool
ports or can rewrite an admitted Input. Veto or timeout stops that
attempt before the Turn begins. Provider retries and later authority
segments do not repeat these admission gates.

Post-commit observation no longer calls Agent Hooks. Use the Agent event
sink for presentation and an authorized EventHandler for durable Events;
neither is a Hook veto. Runtime `hooks::Registration` and `hooks::Context`
now use `class` from `aw_agent_kernel::message::Class`: `Input` for
pre-commit payload edits, `Control` instead of Signal, `Notify` for
observation only. An authenticated cancellation cannot be consumed,
rewritten or deferred. Neither layer adds a verb beyond Next and Defer.

### Publish a native Tool without granting it

`PreparedExtensionTool::new(extension, host_epoch, version, tool)` captures native metadata once, before registration. Return `stage.tool(prepared)?` from the matching Extension’s registration; `snapshot.tool_spec(&key)?` reads the catalog, not a model-visible declaration. The trusted host can call `registry.bind_tool(&key, &mut agent)?` to pin that same entry without changing permissions. Use `agent.permit_registered_source_tool(actor, key.name(), &source)?` separately for the exact Extension source and epoch. Epochs come from the host, not from a Tool manifest. Binding neither replaces an existing same-name Tool nor retargets other Agents.

Use `registry.bind_agent_set(&mut agent, &tool_keys, &hook_keys)?` to select both from one current snapshot. This **activates** the selected Hooks in slice order; it grants no Tool. A foreign key, name collision, or failed publication leaves both lists unchanged.

To replace a catalog registration, drop registry snapshots, bound Agents and retained Tool selections, then call `registry.replace_tool(&key, expected_root_revision, prepared)?`. Replacement requires the same Extension and Tool name with a strictly newer host-issued source epoch. Use the returned key to bind the new definition; a grant for the old epoch does not authorize it.

### Veto one tool-free summary request

Register a native `extension_registry::authoring::ProviderHook` with `stage.provider_hook(id, version, hook)`. The host passes `registry.select_provider_hook(&key, &payer)?` to `SummaryExecutor::execute_with_provider_hook` for one request. The callback sees the selected model only, after the executor checks the journaled summary intent. It cannot change request bytes, obtain credentials or select another payer. `Continue` still requires live source and account authority; a veto settles the existing intent without calling the Provider. Ordinary `execute` and other inference paths do not install or inherit this hook.

### Veto one prepared pipe launch

Publish a native `extension_registry::authoring::ProcessHook` with `stage.process_hook(id, version, hook)`. A trusted host opts in with `launch.check_process_hook(&registry, &key)?` on an `aw_tools_adapter::process::PreparedPipeLaunch`. The hook sees only whether stdin is open, not the command, arguments, environment, pins or credentials. `Veto` returns no prepared launch; `Continue` returns the original preparation. The host must still journal intent and pass its usual authority, cancellation, containment and spawn checks. Publication alone affects no process. This is not the ABI 2 Agent Hook or a system-wide launch policy.

### Parse ABI 2 Tool input

For TypeScript `defineTool`, return a validated domain value synchronously from `parse`; put asynchronous work in `run`. A parser that throws or returns a Promise or thenable gets the ABI 2 failure reply. The SDK does not call `run` or dispatch the next queued request. See the [Process author guide](../../examples/process-extension-ts/README.md#author-a-callback).

### Inspect a Process definition offer

`aw_extensions::inspect_definitions(&options).await?` requires `options.abi = Some(aw_extensions::DEFINITION_ABI)` and explicit process selection. It returns bounded `aw_control::process_extension::Manifest` values after `describe`, identity/pin checks and local compilation of every declaration’s input and result schemas. It neither constructs an Agent nor publishes or activates the declarations. For ABI 2 metadata use `aw_extensions::inspect` as before. The dependency-free [TypeScript View example](../../examples/process-extension-ts/review.mts) serves an ABI 3 offer for one selected name. Its `requested_ports` describe what the View would need, not what the child may call.

For a mixed ABI 3 manifest, use `serveDefinitionOffer` from the [TypeScript discovery SDK](../../examples/process-extension-ts/discovery.mts). The [notes example](../../examples/process-extension-ts/notes.mts) declares an Event, a versioned State key and an EventHandler in one reply. Handler port requests do not activate delivery or authorize a write. `serveViewOffer` remains available for View-only authors.

### Bind ABI 3 Tools, Agent gates and Views from a Rust host

Use `aw_extensions::install_process_members` with one pinned Process and
`SelectedProcessMembers`. Select **every** member (exact owner, role, local
ID, revision, interface). Supply `tools: Some((host_epoch, &tool_pins))`
with a fresh nonzero source epoch. A partial offer publishes nothing.
The returned Tool, Hook, View, Action and Handler keys share the connection,
not authority. See the [working host](../../crates/aw-extensions/tests/agent_members.rs).

```rust
registry.bind_agent_set(&mut agent, &set.tools, &set.hooks)?;
let source = ToolSource::new(SourceKind::Extension, "scribe", host_epoch.get())?;
agent.permit_registered_source_tool(agent.actor().clone(), set.tools[0].name(), &source)?;
```

- Binding a gate releases its matching input on **every** matching callback
  for that Agent. Approve that disclosure independently of the Tool. Prompt
  gets the input text; Tool gates get only call ID and name, plus error and
  truncation flags at result. No arguments, result body or private reasoning
  go to the gates. A veto cannot rewrite or undo a factual receipt.
- A Tool gets only the admitted argument object. Its model name is
  `ext__OWNER__ID` (64 bytes max; no `__` in the owner), effect `Unknown`.
  Registered inspection reports the original member ID. Revoking the Tool
  does not detach a Hook, disable sibling Actions or withdraw a Handler.
- ABI 3 Tool and gate callbacks use the current Agent dispatch deadline.
  Set `ToolPolicy.timeout` and `AgentOptions.hook_timeout`; the Turn,
  Hook chain or auxiliary window may shorten them. Bare calls without a
  dispatch deadline fail closed. `aw_agent_core::cancellation::current_deadline()`
  reports the earliest limit only while polling inline work. It grants
  nothing and does not follow spawned tasks. Standalone Process stop and
  Event publication are refused inside these windows.
- These Agent callbacks request **no ports**. No automatic restart, replay,
  rebind or permission transfer. Treat lost replies as uncertain; inspect
  the original Turn. Processes still run with OS-user authority. This is
  explicit Rust-host selection, not stock CLI ABI 3 attachment.

Select optional Agent Views via `agent_views`. After the core read, pass
only handles approved to see this particular `aw_control::AgentView`:

```rust
let query = aw_extensions::ProcessViewRequest { deadline, cancellation };
let facet = registry.read_included_view(&approved, "scribe.count", &agent_view, query).await;
```

Return the core snapshot even on `ViewFailure`. The Process receives only
`{title, lifecycle, admission}`, no locator, revision, ACL, Turn or port.
The host must authorize both the underlying read and disclosure to the
Process; a permission bit in a supplied struct is not proof. Output is
presentation-only text (32 KiB including JSON quoting). Do not admit it
to history or model context. `AsyncView` uses the same typed registry as
`View`; the synchronous wire reader never waits on a Process. Release all
live users before `registry.remove_view(key, Some(root_generation))`.
A stale selection fails without resolving a replacement by name.

### Publish typed declarations and a status renderer

Use `aw_extensions::install_process_offer` for a mixed offer. Supply the
usual member pins plus the **complete host-approved declarations** for
Resources, Events, State, ordinary Settings and UI, including their schemas.
The host checks these declarations and compiles their schemas before
starting the Process. It reuses the validators only for exact matches in
`describe`, regardless of order. The complete offer must still match before
staging. Bind each definition once inside the staging closure. Missing,
changed, duplicate or rejected contributions abort the whole generation. See the
[working host](../../crates/aw-extensions/tests/actions.rs) and
[peer](../../examples/process-extension-ts/greet.mts).

- `resource` takes host content, not Project approval. `event_type::<T>`
  selects the host codec, not permission to publish. Match the Rust types
  to the reviewed schemas; schema validation cannot attest native code.
- `state` registers the Agent-local contract and the original host owner.
  It creates no persistent value or read/write port. The child receives
  none of the native handles.
- With `aw-extensions/native-ui`, `setting::<T>` requires an ordinary
  definition. Registration does not resolve or disclose a value.
- `status` binds one UI renderer per Extension to a host-selected status
  slot. Call `registry.project_status(&key, slot, ProcessStatusRequest {
  status, deadline, cancellation }).await` only for text authorized for
  that Process. The child gets `{slot, status}`, **not** the UI Context,
  State or ports. The host validates one plain line, rejecting controls
  and bidi overrides. Input and displayed text are each ≤4096 bytes.
  Treat renderer failure as missing presentation. `key.key()` is the
  original UI key for Action binding and withdrawal. Neither rendering
  nor a binding authorizes an Action.

### Invoke a pinned ABI 3 Action

For a trusted host, `aw_extensions::install_process_actions(&registry, expected_revision, &options).await?` selects **one** pinned ABI 3 process and installs its entire Action-only offer in one registry publication. An empty or mixed offer installs nothing. Discovery remains separate. Resolve a returned handle with `registry.snapshot()?.action(&handle)?`; invoking it is a host decision, not an Agent Tool grant.

To require individual Action pins as well as the package pin, call `install_process_callback_set(&registry, revision, &options, &action_pins, &[])`. Supply the complete nonempty Action set, in any order. Before startup, callback installation checks the selected package namespace and any explicitly selected Action or Handler IDs against the native registry’s naming rules. A valid wire label is not necessarily a valid registration ID. Names learned only from `describe` are still checked at installation. The host compares each owner, role, ID, revision and contract version before publication; a missing, extra or changed member installs nothing. Handles follow manifest order. Pins identify advertised versions, not executable contents or port grants.

TypeScript authors can use `defineAction` and `serveActions` for object or scalar inputs. Supply the wire schema and a synchronous `parse` paired with the Action’s typed `run`; invalid or pending parses do not enter `run`. Results remain bounded text. The [Event page example](../../examples/process-extension-ts/event-counts.mts) (`--page-size`, `counts=demo.2`) accepts `{after, limit}` separately from its text-only `read` Action. An input row count is a request, not authorization to enlarge the host’s release.

Call the native `Action::run` with a bounded wire `Body` and `ActionInvocation { deadline, cancellation, nested_calls, setting }`. Authorize the input, audience and any effects first. To release one ordinary setting, supply `Some(&ReleasedSetting { key, value })` from already authorized configuration. A requested port does not read the configuration registry. The child must request `settings_get`, echo this invocation’s scope and ask for that exact key; other keys are denied. A released null means “unset”; `setting: None` releases no settings.

Hosts using AW configuration can call `aw::extension_settings::resolve_key(&settings, path, &key, cli, project)` to get an ordinary typed value and its source. Use the current registry and the original `SettingKey<T>`; a same-named definition from another registration does not match. A selected Project is rescanned and checked against its approved digest even with a CLI override. Resolve afresh before disclosure and pass only the value authorized for the selected callback. A previously released scalar is a copy, not a revocable reference to config.

With the `aw-cli/native-ui` feature, `aw::extension_settings::prepare_process_setting(&definitions, path, &pinned, cli, project)` returns `(ReleasedSetting, SettingSource)` for an ordinary `PinnedSetting<T>`. It checks the exact native registration before configuration I/O and again after reading the layers. ABI 3 integers must be in `[-(2^53-1), 2^53-1]`; an unset value stays `None`. Preparation does not choose an Action or Handler. To disclose the copied scalar, pass `setting: Some(&released)` to the intended invocation; a later withdrawal cannot recall that copy.

Secret settings use the host-only `aw::extension_secrets` API, not `ctx.settings.get`. Pass the live Service’s original Store (or a clone of that handle). For `set`, pass `None` only if there is no prior fact; otherwise pass the revision from `view`, including after `Removed`. A stale revision conflicts before any vault I/O. Replacing a setting requires the existing vault; only an admitted first write with no recorded custody may initialize one.

If `reset` reports a vault I/O error, inspect the redacted `view` before retrying: `Removed` can already be committed at the next revision while the encrypted item remains. Restore the original key and items, then use `reclaim_retired` for cleanup rather than resetting the setting again. A private read cannot initialize a missing vault.

For `ctx.tools.registered()`, pass `invocation.with_registered_tools(&caller, &agent, &["count"])?` to `invoke`. This discloses only the selected version-pinned Extension Tool identities from that caller’s Agent, without probing Tools or returning their schemas. `&[]` releases an empty list; omitting the release denies the read. Each request checks the original registration selection. The selection pins those Tool definitions while held, not their authority owner. It neither reads nor changes callability or model visibility and cannot authorize execution.

A trusted native callback with `HookContext::tools` can instead pass
`invocation.with_tool_view(inspection, ToolView::Visible)?` to one selected
Action or Handler. Choose exactly one of `Registered`, `Callable` or `Visible`
from `aw_control::process_extension::ToolView`. The whole native inspection
scope must consist of version-pinned Extension Tools. Authorize disclosure
to the peer separately. On each nested read, `ctx.tools.callable()` checks
availability, Actor policy and the current Envelope. `ctx.tools.visible()`
also checks this Prompt’s current restrictions or the originating Tool
invocation’s declarations. Only pins are returned. A different view is
denied; no Tool call, visibility write or Process Agent gate port is granted.

For one explicit Prompt restriction, pass the **two separate** native
capabilities to `action.invoke_with_tool_visibility(invocation, input,
inspection, visibility)`. Authorize both disclosure of visible pins and the
right to hide any scoped Tool. Both capabilities must cover the same
registrations in this Prompt. `tools_inspect` allows only the visible view
here. With `tools_set_visible`, the first `ctx.tools.setVisible(pins)`
consumes the offer even if refused. Supply the complete subset to keep;
`[]` hides all scoped Tools. The host checks full pins, current availability,
policy and prior restrictions. No change outside scope, restoration of hidden
Tools, invocation grant or durable Agent edit. A lost Action reply does not
undo a restriction. Inspect the native view before continuing.

For `ctx.models.read()`, the host can pass `invocation.with_models(&caller, &current, &alternatives)?` to `ProcessAction::invoke` or `ProcessHandler::invoke`. Supply the authenticated caller and explicitly selected leases from one account registration. This releases at most 32 distinct ABI labels, current model first. Each nested read checks the declaration and original live grant again. Revocation or same-name replacement denies a previously prepared release. A plain invocation exposes no models. The [model choices peer](../../examples/process-extension-ts/model-choices.mts) gets names and the selected name only—not account metadata, `models_select`, or inference authority. The [`ready` Handler](../../examples/process-extension-ts/ready.mts) (`--with-models`, `ready=demo.4`) reads the same projection alongside a separately released Event count. Neither reading the names nor returning the count settles its Store receipt.

For one **run-local** choice, use
`action.invoke_with_model_selection(&actor, invocation, &mut run, &target)`.
Both values are existing `ProviderSelection` leases. Authorize disclosure
of the target label as Action input and the change separately from reads.
The first `ctx.models.select(name)` consumes the offer even on mismatch.
`run.try_change_model(&target)` checks the original account registration,
Actor, payer and both model grants at the change. It never registers a
model, changes Agent defaults, calls a provider or authorizes inference.
Inspect `run` after a missing or misleading result; a failed Action can
follow a successful choice. Revalidate before use.

With the optional `aw-extensions/store-events` feature, use `ReleasedEventPage::new(&store, &registry.event_types(), &key, &caller, &agent, checkpoint, limit)?` and pass `invocation.with_event_page(page)` to `invoke`. Select a version-pinned `EventKey<serde_json::Value>`, an exact Agent and a checkpoint from its native typed reader. This releases **one read of the full authorized typed payloads** to the selected child, not a field mask. The peer must declare `events_read` and ask for the exact Event pin and starting checkpoint within the host’s row limit. Rows come from the Store at read time. An unused release does not keep the Store or its `owner.lock` open. If the original Store closes, the peer receives `unavailable`, even if a new owner has reopened the same directory. To continue after an ordinary reopen, authorize a fresh release using a still-valid typed checkpoint. A later ACL regrant or same-name reinstall does not revive a release. No `now`/`earliest` baseline, live wait, publish or ACK; another page requires another explicit release. This feature is off by default.

Event checkpoints identify a durable schema, not the codec implementation revision. After a compatible codec replacement, the same checkpoint can replay the original row IDs. The release must use the current registration, and the peer must request its exact component pin. Changing the schema version makes the old checkpoint stale.

A TypeScript consumer can pair an Event pin with a synchronous domain parser using `defineEventReader(pin, parse)` from `event-read.mts`. Call the reader with `ctx.events`, the checkpoint and the limit. It makes one port call and returns typed rows with their original IDs and cursor only if all rows parse. Parsing happens in the child after disclosure of the full payloads; it does not narrow the host release or ACK a receipt.

To disclose more than one projection in a callback, chain the releases, for example `invocation.with_registered_tools(&caller, &agent, &["count"])?.with_models(&caller, &current, &[])?`. Adding a second release for the same port or a release for a different Actor fails before dispatch. The Actor match alone grants nothing: each selection or Store page still needs its original owner’s authorization. Set `nested_calls` for the total number of requests across all ports; adding a release adds no credit or time. An optional setting is still just the value explicitly supplied by the host.

All Actions in the offer share one Process. A busy callback returns conflict rather than queuing a second callback. Cancellation after dispatch, invalid replies and exhausted nested-call credit retire the connection. A correlated `permission_denied` is a returned fault; `unknown_outcome` is returned for inspection and retires the connection. Do not retry an uncertain effect. The peer has no general Action dispatcher, durable Handler activation, automatic restart or OS sandbox. See the [text Action peer](../../examples/process-extension-ts/greet.mts).

If trusted host code awaits another ABI 3 callback while serving a port
(for example a UI interaction), each Process needs its own explicit
authorization. The same task shares **limits only**: root depth 0, at
most 8 nested levels, the earliest deadline and every enclosing
cancellation. Each `ctx.*` request, even a refusal, costs one credit at
every level (at most 256 for the root). No inherited setting, Actor
grant or port. Host Event publication and Process stop must remain standalone. Await
nested callbacks inline: a started child cannot resume outside that
parent. Spawning a separate task is not a supported delegation mechanism;
task-local limits do not grant or supervise detached work.

To restart after loss, inspect the original effect first. Drop live implementation/snapshot pins and withdraw the old handles with `remove_action(&handle, Some(current_revision))`. Each withdrawal publishes separately. Call `install_process_actions` explicitly at the new root revision: it starts a fresh Process, validates `describe` and publishes the whole replacement offer or none. An identical manifest revision does not revive old handles or replay the call. Resolve the returned handles and authorize any new invocation independently.

### Lend one journaled native Read to an Action

A trusted native Tool with **Unknown** effect can call this inside
`Tool::execute_with_read` on its original `&mut NativeReadPort`:

```rust,ignore
let request = aw_tools_adapter::JobsGet::new(&selected_turn);
let response = action.invoke_with_tool_read(port, request).await;
```

Authorize the selected Process, complete request, child call ID and
**full** output disclosure first. The [Turn status example](../../examples/process-extension-ts/turn-status.mts)
uses a host-selected canonical Turn, not a model-selected Job or output
tail. Native `jobs_get` and the other unchanged Jobs registrations retain
`aw-jobs-v1`, interface 1. Only `jobs_send` now uses `aw-jobs-v2`,
interface 2. A pin alone cannot run anything.

- Select the exact native parent and distinct versioned Read leaf with
  `authorize_authored_read`. Both need their own current Actor grants.
  No claim route, recursive Tool, unjournaled parent or Tool-stage Hook.
- The Action declares only `tools_call`. It gets `{tool, arguments}`, one
  request and at most the parent's remaining time. The host compares the
  complete pin and object, then invokes the retained request through
  `PreparedNativeRead`. Preparation is not child admission.
- The original Turn owns call and byte limits, cancellation, intent and
  settlement. The peer receives the acknowledged child ID and ToolOutput,
  including error/truncation flags, not a new provider message. An oversized
  reply or lost Action return can follow a settled Read. Inspect the parent
  and child journal records; never retry based on Action text or absence.

This is not standalone Tool execution, inspection authority, a Process
launch grant or a write/control port.

### Request one host-approved Process stop

For an explicitly trusted, standalone Action declaring only
`process_control`, use the live `aw::agent_jobs::Router` bound to the
original Actor and persistent Store:

```rust,ignore
let stop = router.prepare_process_stop(&origin, &process_ref, key.clone())?;
let response = stop.invoke(&action, invocation).await;
let original = client.operation(&key).await?;
```

Prepare against one running Process root on that Agent. Allow the peer
to receive a fresh opaque alias and the **Applied request ID**, not a PID,
canonical Job ref, operation key, output or stdin. No Graph, Node, Turn,
launch or signal selection. The first request spends the offer even on
mismatch. The original publisher, writer, disclosure, Control, Actor
envelope and exact `jobs_cancel` grant must remain live. This host request
targets the same Job without a revision precondition.

The [Action](../../examples/process-extension-ts/stop-process.mts)
can return arbitrary text or disappear. Check the original keyed
`JobsCancel` receipt. Applied means the owner accepted a stop request,
not that the Process or descendants exited. Observe settlement separately.
A dropped wait can race the commit: never repeat on an absent or uncertain
reply. The lower-level `invoke_with_process_stop` adapter only polls a
trusted host’s lazy request; it provides no authorization of its own.

### Publish one host-prepared Event

`aw-extensions/store-events` also supports an isolated, host-initiated
Action. Use it only for **public data you already authorized for both
the source and the Process**. Not for a Turn, a Handler reaction, protected
input or data derived from another port.

```rust,ignore
let prepared = store.prepare_event_publication(
    &actor, &agent, operation.clone(), &registry.event_types(), &count, json!({"n": 7}),
)?;
let result = action.invoke_with_event_publication(invocation, prepared).await;
let committed = store.host_published_event_id(&actor, &agent, &operation)?;
```

Use a version-pinned `EventKey<Value>`, a fresh host operation key and a
callback declaring only `events_publish`. Supply credit and no setting.
The host-approved object is the entire input. Only the first nested
request can publish it, with that exact pin and value. Current Control
of the same idle open Agent, access generation, revision, history head,
live registration, deadline and original Store generation are checked for commit.
The Store derives the source manifest. No caller-selected subject or
disclosure policy. The [example](../../examples/process-extension-ts/event-counts.mts)
returns the ID, but **an Action return is not a Store receipt**.

After loss or cancellation inspect the original operation, never replay the
Process to find out. The ID is the same one a reader sees. A missing ID
does not prove absence: commit can race cancellation, and historical
receipts may not have one. Inspection rechecks disclosure and needs no
live codec. New native and model publications retain the ID; the closed
Control v2 marker stays unchanged. Preparation neither reserves the key
nor holds the Store open.

### Present one Action interaction

With `aw-extensions/native-ui`, call
`action.invoke_with_ui(&caller, invocation, input, interaction).await` on
the selected `ProcessAction`. Authorize both the presentation and disclosure
of the answer to that Process. Supply an `aw_ui_extension::Interaction`:

- `Notify`: exact text and a lazy public receipt (ABI label).
- `Confirm`: exact prompt and a lazy boolean answer.
- `Select`: exact prompt, 1–32 ordered, distinct ABI labels and a lazy
  zero-based index or dismissal. The child receives the label or `null`.

Use plain text (1–4096 UTF-8 bytes, no controls or bidi overrides). The
first `ctx.ui.*` request consumes the offer; only an exact match polls the
surface future. Recheck live surface authority there. Return
`RegistryError::HostRejected` only for refusal **before** display.
Other surface errors, invalid answers or cancellation after dispatch
require inspection, not replay. The original callback deadline and
credit apply. No Handler, renderer or ordinary `invoke` gets this port.
Neither a receipt nor a positive answer authorizes another effect.
See [palette](../../examples/process-extension-ts/palette.mts).

### Bind a Process Handler to a durable subscription

`aw_extensions::install_process_handler` accepts a single Handler-only ABI 3 offer. Select both the pinned Process and the exact Handler definition; supply the host-approved Event selector and delivery schema version separately. Installation neither activates a cursor nor discloses an Event.

`key.component_version()` identifies the selected Handler member (implementation revision and interface version), not the package revision. `key.schema_version()` identifies the delivery schema. For a checked component bundle, call `resolver.event_handler_with_schema(&component_ref, &key, expected_delivery_schema)`. For example, member `indexer@r1` with interface 2 and delivery schema 7 requires all three values; the `resolver.event_handler` shorthand is only for matching interface and schema numbers. This lookup returns the registered implementation, not permission to invoke it, advance a receipt, or attach a replacement.

For an offer containing one Handler and Actions, use `install_process_callbacks(&registry, revision, &options, &action_pins, selected_handler)`. Supply every Action’s exact `DefinitionRef` and a `SelectedProcessHandler` carrying the exact Handler pin, selector and delivery schema. The host publishes the entire set in one registry revision or none. The returned handles share one Process, not grants: a lost Action connection also retires its Handler, but cannot suspend an unrelated subscription. Role-only installers still refuse mixed offers.

For two or more Handlers from one Process, `install_process_callback_set` takes the Action pins and a slice of `SelectedProcessHandler`s. It returns separate `actions` and `handlers` lists in manifest order. A duplicate, missing or conflicting definition rejects the entire set. Attach, poll, suspend and resume each Handler with its own selector and service authority. If the Process is lost, all its callbacks stop working; observing loss on one binding does not suspend or ACK its siblings. After an explicit reinstall, inspect each original receipt independently before deciding whether to ACK it. For TypeScript, pair each parser with its typed callback using `defineEventHandler`, then pass the prepared Handlers and an explicit Action list (possibly empty) to `serveHandlerSet`. The `ready=demo.3` example (`--two-handlers`) accepts a count object for `report` and a string for `title`. The single-Handler helpers still work.

With `aw-host/process-handlers`, call `ProcessHandlerBinding::attach(&store, &registry, &key, &authority, start)`. First attachment establishes a baseline. Replacement requires a **suspended**, compatible cursor and a strictly newer Handler registration revision. The original service authority, placement, Store generation, baseline and outstanding receipt stay in force. An active cursor, a same-numbered registration from a restarted registry, or a changed schema is not a restart grant. Inspect a refused attachment; do not clear the receipt or silently rebaseline.

For a direct executor attachment, pass the original Handler reader and typed key to `store.events_handler_attach_executor(&reader, &key, &authority, start)`, not just a descriptor. The Store rechecks that exact registration at commit. Withdrawing it after lookup prevents attachment even when a host still holds the live implementation. Unrelated publication does not invalidate the key. Withdrawal after attachment is not suspension.

To disable a live Handler deliberately, call `binding.suspend(&authority)?`. This consumes the binding and uses the same one-use Store target captured at attachment. A successful suspension stops durable delivery, preserves any pending receipt, and leaves sibling callbacks alone. It is not an ACK, cancellation of an in-flight callback, withdrawal of the definition, or proof that the Process exited. Dropping the binding alone does not suspend the cursor. On error, inspect the original cursor rather than suspending by name.

For a Handler that also reads a typed Event page, `aw-host/process-handler-events` enables both `process-handlers` and `aw-extensions/store-events`. The [two-Agent example](../../crates/aw-host/tests/process_handler/event_page.rs) passes a checkpoint from an inbox delivery, then separately releases one page from the meter Agent. A receipt is not a View grant on the meter. The page cursor cannot advance the inbox receipt; ACK that receipt separately.

Poll the original Store as the service principal. After authorizing disclosure and effects, pass only the released fields to `binding.handler().invoke(ctx, body)`; a success is not an ACK.

For automatic loss handling, drive `binding.suspend_on_retirement(&authority)` in the host’s task scope for each attachment. Dispatch concurrently through the same Handler obtained from `registry.snapshot()?.event_handler(&key)?`. A poisoned connection wakes supervision even when a sibling made the call. Unix child notifications (a timer on non-Unix) prompt an exact leader check; neither the notification nor a busy callback proves exit. Cancelling the wait retains the suspension target. An observation error requires host attention.

Alternatively drive `binding.suspend_if_retired(&authority)` on host liveness checks. Neither attachment nor registration spawns a watcher. Both paths target only the captured activation. There is no implicit restart or permission to rerun the outstanding receipt. The [real-child example](../../crates/aw-host/tests/process_handler.rs) checks the old result before ACKing after explicit reload.

TypeScript authors can use [`serveEventHandler`](../../examples/process-extension-ts/handlers.mts) with an input schema, a pure synchronous parser and a text-returning callback. The [ready example](../../examples/process-extension-ts/ready.mts) accepts just the released count, not the full Event or receipt ID. Its `Ready: 3` return is data; the host retains the receipt and ACK authority. For a mixed peer, `serveActionHandler` routes by role **and** local ID. The example’s `--with-action` mode advertises manifest `demo.2`: `report` as an Action takes text and requests a setting, while `report` as a Handler takes the released count and requests no ports.

To give the Action a different input type, pass a `defineAction(...)` result in the mixed offer’s `actions` list. In `ready --typed-action` (`demo.5`), select Action `report@v2` for `{title}` and Handler `report@v1` for `{count}`. The host checks the selected schema; the child runs only that member’s parser. The Action still needs a separate `prefix` release, even when the Handler has a pending receipt.

### Suspend only the Handler activation you observed

For delayed host work, call `store.events_handler_prepare_suspend(&definition, &authority, active.activation_generation)?` while the selected Handler is active. Later, `target.suspend(&authority)?` checks the service authority and the original open Store, restore generation, registration and baseline in the suspension transaction. It stops delivery without consuming an outstanding receipt. Use `events_handler_suspend` for an explicit administrative disable by name. Neither API detects Process exit. A restart that reuses the same durable registration and baseline is indistinguishable at this layer; the host must establish fresh executable identity on replacement.

## Pin a native Event, handler or View

For checked harness preparation, pass a `ComponentVersion` in place of the
schema number. For example, in `ExtensionRegistry::register`:

```rust
let key = registration.event_type::<Decision>("accepted", ComponentVersion::new("decision-v2", 1)?)?;
```

The graph must name that Event's extension, ID, revision `decision-v2` and
contract version `1`. The Event payload still uses schema 1. The same rule
applies to `event_handler`, `view` and `wire_view`. Bare schema numbers still
work for ordinary registration and lookup, not for checked harness pins.
Neither the pin nor a matching schema grants access to an Event or View.

`SessionStore::events_publish_typed` and `SessionHandle::publish_typed_event` check the exact Event key before encoding and again at Store commit. A same-name reinstall cannot finish a publication prepared with the old key. Unrelated registry changes do not invalidate it. Registry contention can return a conflict without committing the Event; manual Events need no registry fence. Custom Event data must be an object of at most 4096 compact JSON bytes, including escapes, with nesting depth at most eight (root at zero). The Store and ABI 3 Event port use the same check. These bounds apply to the encoded value, not to memory or time spent in a trusted native serializer.

`SessionStore::events_read_typed_page(&reader, &key, &actor, &agent_ref, after, limit)` reads one registered schema from one canonical Agent. Start at `Now` or `Earliest`, then pass the returned `next` checkpoint. Each `TypedEvent<T>` carries the original Event ID and decoded data. A manual Event with the same subject does not occupy a result slot. The normal scan bound, current access, disclosure and retention checks still apply. A compatible reinstall can resume with a fresh key; a different schema or an untyped read cannot reuse that checkpoint. Reading neither advances a Handler nor ACKs a receipt.

To wait on a typed checkpoint in Rust, use `store.events_read_typed(&mut reader, &key, &actor, &agent_ref, after, limit, wait_ms).await?` with one registry reader per waiting task. `Now` and `Earliest` return a baseline immediately. A checkpoint wait (0–30,000 ms) rechecks the original key and current access on each Store wake and at timeout. Manual Events do not become typed results. All scans for the call share one 4,096-row allowance; an empty page can carry a new `next` checkpoint. Use that checkpoint to continue. This does not give a Process callback a waiting port or extend a previous release.

For a native Handler, call `reader.decode(&key, delivery.event.schema.as_ref(), delivery.event.data.as_ref())?` on an authorized delivery. If application deserialization withdraws the selected Event type, decoding returns an error rather than the typed value. An unrelated registration does not invalidate the key. This check neither undoes effects inside trusted Rust code nor advances the pending receipt.

## Restore a versioned Git baseline

Use `GitCheckpointRestoreHost::restore_versioned_baseline` for independently
retained destination versions, not to replace captured checkpoint sources.
On interruption use `resume_exact` or `abandon_exact` with the original
`CheckpointRestoreRequest`, request ID and `CheckpointRestoreLayout`.
`baseline: Some(set)` must match every original anchor, including access and
checkpoint policy; `None` selects only captured sources. Inspection never
rematerializes. The host supplies a fresh whole-layout fence through final
settlement. Abandonment releases only private worktrees, not baseline refs.
See [CLI approval and recovery](CLI.md#restore-history-with-a-retained-git-baseline).

## Native driver registration

`aw_agent_core::ExtensionRegistry::register` can publish Source, Sandbox and Vault
implementations together with Hooks, Events or Views. The builder takes local driver
IDs and supplies the extension namespace. Use `root.source_drivers()` with
`SessionStore::open_with_sources`; the Sandbox and Vault facades likewise feed their
existing consumers. A snapshot and a leaf reader resolve the same typed handle.
Registration does not bind a source, authorize a process or grant a credential.

For a new signing provider and a preselected stdio broker, use
`provider.register_with_broker(&root.vault_providers(), store.clone(),
&actor, agent_ref, entry, writer_epoch)?`. Selection failure publishes
nothing. With an already registered provider, use `SigningBroker::select`.
Neither creates an Agent grant. Selection checks the owner and writer
through key validation. A fresh attachment, even an unchanged one,
checks the current grant conditions before reading the key. Replaying
a settled request reads its receipt, not the key.

Process broker launch checks the key inside the original launch fence.
Each signature requires the original provider decision and a current
grant and writer. Reopening the configured provider creates a new
authority; old grants do not revive.

For a checked harness dependency, supply the native implementation revision and
interface version at registration. For example, inside `root.register("example", …)`:

```rust
let version = DriverVersion::new("git:v2", 1)?;
let key = registration.source_driver(("checkout", version), schemas, implementation)?;
```

Declare `SourceDriver / example / checkout / git:v2 / 1` in the graph, then call
`resolver.source_driver(&reference, &key)?` inside `FrozenComponents::from_resolved`.
`sandbox_driver` and `vault_provider` work the same way. Builtin keys use owner
`aw:builtin`; an extension named `builtin` remains distinct. Bare keys still work
for direct use, but cannot satisfy checked preparation. Source artifact schemas,
Vault projections and local registry revisions are not component versions.

Root CAS covers the whole publication; leaf CAS uses that leaf's revision. An
aborted handle cannot resolve a later retry. Drop retained snapshots and other
facades before exclusive driver maintenance. The Store still checks live users,
retained artifacts and recovery compatibility. See the [native Host consumer](../../crates/aw-host/src/source_process.rs).

### SourceDriver compatibility

Implement `SourceDriverCompatibility::validate_retained` for every native
SourceDriver. Check the original binding, checkpoint and anchor, binding and
materialization recipe, or recovery descriptor and its original input. Reject
missing evidence you need. `resolve` checks schema support only. Validators
can run inside a Store transaction: no I/O, effects or Store/registry reentry.

Install drivers before opening the Store. Missing or incompatible definitions
leave affected dependencies in `RecoveryRequired`, not permission to replace
the input, retry an effect or discard custody. The Store validates again at
use. To upgrade with retained dependencies, explicitly implement
`SourceDriverUpgrade<Previous>` (even for `Self`) and validate the predecessor
configuration. `replace_compatible_source_driver` checks that contract and all
retained artifacts before publishing. Failure preserves the original handle
and revision. Success does not clear startup diagnostics or grant access.

An unresolved mutation still pins its driver. Maintenance of an unrelated
driver requires proof for **every** outstanding mutation: a single owner
in the current Store generation, a complete hazard set and original evidence:

- Capture, restore, Sandbox construction or attachment: an unresolved
  receipt. Attachments also pin every prior binding’s driver, including
  a replaced source. The unpublished Project, revision, layout and bindings
  must still match. First attachment fences the root and working directory.
- Direct Tool or Graph node: the stopped or fenced owner's attached,
  closed Run, exact Input, journal claim and terminal evidence, unchanged
  Agent–Sandbox binding and complete source set. A closed Run is **not**
  physical settlement. Recover the original effect separately.
- Cleanup: match the retained anchors of a retired checkpoint or the
  full retained layout of a closed Sandbox. Named release requires the
  original Applied materialization and exact open Sandbox revision.
  Sibling bindings stay pinned. Maintenance neither retries physical
  cleanup nor releases the mutation barrier.

Active, raw, partial or otherwise unattributed leases block all driver
changes. An empty dependency list is not clearance.

## Reviewed Git worktree handoff

With `aw-git/source-driver`, a trusted host can preserve staged changes
separately from working changes in a new detached checkout:

```rust
use aw_git::{RepoPath, Repository, source_driver::WorktreeHandoff};

let repo = Repository::discover(trusted_git, source_checkout)?;
let selected = [RepoPath::new(b"new_file.rs".to_vec())?];
let plan = WorktreeHandoff::plan(&repo, fresh_private_destination, &selected)?;
let reviews = plan.reviews()?;
// Display the existing Review values, base, and selected paths. Obtain
// confirmation for plan.identity() and retain its descriptor in the
// host's original Prepared receipt before executing under live fences.
let child = plan.execute()?;
assert_eq!(plan.inspect()?.root(), child.root());
```

The read-only plan pins the base, separate stage-0 and Git-normalized
working-tree fingerprints, selected untracked paths and approved physical
locations. It does not retain three complete tree maps while waiting for
review. The Review set is checked against the actual tree delta, not just
Git's status listing; staged, unstaged and selected untracked diffs use
the ordinary Review primitive and one status scan. The aggregate patch
limit is 2 MiB. The selection is bounded by the existing path-count limit
and 512 KiB of literal path bytes. Changes to the reviewed content or
base refuse the old plan.

Only explicitly selected eligible untracked regular files are transferred.
Ignored and unselected files are excluded. A staged deletion that reappears
as an untracked path is excluded unless selected. Hidden/conflicted/
intent-to-add index entries, missing staged blobs, executable filters and
submodules are refused. Normal Git normalization applies to tracked content.

Execution reuses the checked private-index and locked-worktree
materialization, writes the approved blobs to the shared object database,
creates the specified child and verifies both child trees. It never
rewrites the original index or working files. No implicit Agent binding,
checkout selection, branch creation or grant follows.

For cold inspection, retain the serializable
`WorktreeHandoffDescriptor` from `plan.descriptor()`. It contains the
original identity, base, fingerprints and exact selected paths, not the
source content or absolute source/destination locators. Supply the
original, independently approved physical locations again:

```rust
use aw_git::source_driver::WorktreeHandoffDescriptor;

let retained: WorktreeHandoffDescriptor = serde_json::from_slice(prepared_descriptor)?;
retained.validate()?;
let origin = Repository::discover(trusted_git, approved_source_checkout)?;
let child = retained.inspect(&origin, approved_destination)?;
```

Inspection verifies the same repository, operation marker, detached base,
staged and working content and complete physical child namespace. It does
not recapture the parent's working files, execute a recipe, or delete
anything. Missing, partial, modified or mismatched results require
inspection; never automatically retry creation. Retain current source,
destination and Git administration authority through review, execution,
inspection and publication. A descriptor or Git lock marker is not a
grant. This direct library path leaves durable Prepared custody to the
caller. For managed Sandbox construction, use the owner below.

### Owner-managed reviewed derivation

With `aw-host/git-source-effects`, use the existing
`GitCheckpointRestoreHost::derive_reviewed_sandbox_exact` with the exact
open parent Sandbox revision, fresh layout, stable original request key
and all live human-approved `WorktreeHandoff` plans in canonical named
source order. The independent `GitRestoreFence` covers the original
parent sources, destination and Git backing through publication. Only
the exclusive Store owner can admit this effect.

The normal Sandbox constructor retains the review commitment in the
Git driver's recovery schema 5 before writing any child. The receipt
contains the pinned base, review digest, original binding and target;
it does not duplicate file contents or the selected-path list. Only
the live first-attempt plans permit execution. The original key's
published result is a read-only receipt replay, not a new selection.

After an uncertain result, reopen the same Store and use the existing
`resume_sandbox_derive_exact` with the original parent/revision,
request key, layout and renewed independent approval. Inspection
reconstructs the exact reviewed commitment from the child, verifies
its complete physical namespace, operation marker and binding, and
publishes through the original source barrier and held fence. Do not
recapture or replay the parent. Ordinary derivation, older recovery
schemas, checkpoint semantics and automatic clean-parent delegation
are unchanged. No new SQLite schema or operation ledger.

Replace or retire an exact unchanged reviewed child via the existing
managed source replacement/release/close lifecycle. A missing child is proven absent
only when its original registration is also absent. Partial or
changed materializations remain unresolved; no implicit discard.
### Offline reviewed handoff

Use the existing private `sandbox-derive` approval document, adding
`reviewed_sources` with one named selection for every required parent
source. Paths are literal UTF-8 repository-relative names, not globs:

```json
"reviewed_sources": [
  {"name":"code","selected_untracked":["new_file.rs"]}
]
```

An empty selection includes only tracked staged and working content.
The other approval fields (Store, manager, exact parent revision, binding,
repository identities and private destination) keep their existing meaning.
Keep independent source and Git-backing authority; this offline profile
still requires private ordinary parent checkouts and a fresh named layout.

```sh
aw sandbox-derive --state-dir "$STATE" "$APPROVAL" "$PARENT" "$REQUEST" --review
# Inspect every source and change in the returned JSON.
aw sandbox-derive --state-dir "$STATE" "$APPROVAL" "$PARENT" "$REQUEST" --review-digest "$DIGEST"
```

Preview uses the original read-only construction admission and Git Review.
It discloses the independently approved source/target, base, selected paths,
tree fingerprints and complete diff lines, under a 2 MiB aggregate patch
budget; truncated reviews are refused. It creates no construction receipt,
Git object, index change or worktree. Retain the returned `review_digest`
and original request key. The digest binds the Store, manager, parent
revision, destination/layout, request identity and exact source plans.
Confirmation reconstructs the same plans and refuses a mismatch before
Prepared admission. Reviewed approvals cannot take the ordinary derive
path without confirmation; initial reviewed construction is offline CLI
only, not an implicit stdio/model operation.

Use the existing `--agent-recover` (or explicitly authorized
`--agent-abandon`) on the original request; never generate a fresh key to
resolve an uncertain outcome. Applied receipts replay without opening
the approval again. Unresolved recovery uses the original owner recipe,
not the current review or untracked selection. The local
[VS Code consumer](../../examples/vscode/README.md#review-a-worktree-handoff)
renders the complete preview and confirms its original digest through this
same CLI. It refuses dirty text buffers, retains the original request key
and never saves or switches the editor workspace. The offline profile
does not attach or activate a running Agent.

## CLI subprocess integration

SDK clients spawning aw now supply canonical long options only, including --provider-profile, --model-id, --provider-base-url, --state-memory-only, --tools-mode and RPC subcommand --agent-stdio. The standalone Rust and Python RPC examples were updated to use those exact aw arguments; their own example-client parameter naming is independent. All previous CLI long aliases have been dropped. The offline aw cli schema v2 is the supported machine-readable flag inventory, with NO old-name migration fields. No compatibility switch or argv rewrite helper is shipped.

The schema preserves typed Arg IDs, short flags, environment names (never values), defaults, accepted values, requiredness and headings for the compiled feature cut. CLI naming does not create tool, account or Session authority. Pin a repository revision for these pre-1.0 source libraries; current validation is listed in [release readiness](../plans/release-readiness/TODO.md).

---

## E5 — public versioned C ABI and independent native C11 consumer

New portable package aw-embedded-ffi (no_std+alloc; wasm32v1-none check) exports the 11 C ABI v1 functions declared by include/aw_embedded_ffi.h: ABI/layout inspection; create/start/model_step/tool_step/cancel; state and bounded answer/trace copies; explicit destroy. No C strings or mutable Rust references cross the boundary, and all host input labels/tool/source grants and the callback table are copied on construction. Future structs must honor exact tool-array stride and prefix-compatible config/callback sizes. No implicit allocator/panic, std provider, network, credential fallback or background effects in this portable rlib.

The independent C11 test under examples/sdk-embedded-ffi-staticlib proves ABI layout, read/write buffer bounds, two genuine model callback steps, one source-authorized tool effect, journal order and final ten events. It tests negative ABI shapes, callback reentry BUSY without violating Rust mutable aliasing, dynamic grant revocation, refused tool intents and uncertain tool receipts, and also conservatively blocks disposal of an ambiguous paid model callback after ModelStarted but before ModelSettled. The native C staticlib wrapper intentionally uses a standard C runtime and panic=abort; **not** an E4 libc-free final C executable or E6 firmware. Future true embedded C host owns allocator/panic and hardware/transport callbacks. See [E5 ABI README](../../crates/aw-embedded-ffi/README.md), [independent C link fixture](../../examples/sdk-embedded-ffi-staticlib/README.md).

---

## E4 — independently embeddable safe Rust Agent, native ELF libc-free host

E4 adds ONLY an independent example consumer, not a new SDK Engine. A real no_std+alloc aw-embedded Agent backed by the SAME aw-agent-kernel transitions as hosted aw-agent-core is built with a target-local panic=abort closure; the separate native Linux host supplies its own bounded allocator, panic handling, memcpy/memmove/memset/memcmp/bcmp compiler primitives and raw write/exit syscalls. Its ELF is linked without startup CRT, libc, dynamic loader or imports, audited and actually executes the independent E3 fake model/tool/journal path. Debug and release native executions and a fail-closed negative/panic witness pass. The safe aw-embedded/aw-agent-kernel public API and the full standard std-first hosted Agent are unchanged.

The example is under [sdk-embedded-native](../../examples/sdk-embedded-native/README.md) and its reproducible test is the removed aw_e4_native_libc_free_smoke helper. This is **Linux x86_64 native libc-free**, NOT x86_64-unknown-none firmware, an ARM board runtime, or an E5 C ABI SDK. A Rust extern C _start/host compiler symbol is not a public opaque aw ABI. The C ABI is documented separately above; firmware and additional native targets remain in [embedded platforms](../plans/embedded-platforms/TODO.md).

---

## R12 external RPC clients and bounded public Agent events

The std-only aw::headless::Driver calls the ordinary hosted Agent, never constructs a second provider/tool loop. Output and stdio RPC serialize bounded public event projections only, retaining actual provider-account custody and tool-origin restrictions in the host. A request ID is unique within the process but does not certify global durable idempotency. Separate accepted, delta/receipt and settled events make network or pipe ambiguity explicit; the exact saved Session must be inspected rather than automatically resending an uncertain prompt after reconnect.

The standalone Rust SDK package aw-rpc-client-example in examples/sdk-rpc-client depends only on serde/serde_json and standard IO, not aw-agent-core, provider or Session internals. Its typed client reports TransportUncertain on pipe loss and rejects bad version or nonmonotonic messages. A Python standard-library-only client independently implements the same protocol. Both are tested as external processes talking to real full and minimal aw binaries and isolated mock SSE providers.

Bounded recent-message and tool-result projections omit raw signed provider-private continuation, OAuth/SecretStore credentials and headers. --diagnostics-protocol only logs event names and frame lengths to stderr; no raw wire capture.

---

## R11 — host-owned project resource admission and existing Agent boundary

One aw::project_resources::Catalog exposes bounded source-pinned scan/verify/trust/revoke, ancestor instructions, named prompt templates, SKILL.md and strictly typed named themes; no new provider/tool loop, remote service, script engine or secret store is instantiated. Source discovery is confined to explicit canonical UTF-8 project root and current descendant working directory via platform scoped_fs Root, with incomplete directory/symlink/hardlink rejection and max 96 files, 512KiB aggregate, 64KiB per source and 24 ancestor levels. Secret-free ProjectResourceTrust metadata is merged by existing locked FileConfig CAS; no authority can be derived from a project file. A host must validate trust at admission and revalidate before each new prompt.

A Rust host can register a `PromptRegistry` of `Content::Project { name, sha256 }` references as a typed Resource with `stage.resource(...)`. To render it, call `aw::extension_prompts::compose_project_resource(&definitions, &handle, &base, config_path, (root, cwd))`. The handle must resolve in that registry. The bundle must be nonempty and contain only Project references attributed to its registering Extension. Each render checks the current Project approval and each named template’s pinned digest. Approving edited files does not update a registered digest. The returned text contains quoted reference data; rendering alone does not modify an Agent, admit model context or grant a Tool.

The full and JSONL-minimal CLI share ResourcesArgs (--resources-*), and all model-visible user prompts still run through the established Agent with current account/effect journaling. Templates interpolate only user-supplied input and up to 16 explicit NAME=VALUE variables. SKILL.md accepts bounded name/description frontmatter only. Native UI UiConfig.theme_accent optionally overlays one validated #RRGGBB accent on the established System/Light/Dark semantic palette; no second theme renderer. Full SQLite SecretStore/OAuth and minimal explicitly selected env API secrets retain existing custody; no homemade JSONL secret vault or subscription OAuth is claimed. Named resources are intentionally disabled for browser/owner/Workspace hosts pending a separate authenticated trust interface.


---

## R10 durable compaction and conservative provider-attempt SDK (2026-10-10)

For a read-only native preview, publish `stage.compactor(id, version, implementation)` and call `snapshot.preview_compaction(&handle, &policy, &released_history)`. The callback receives borrowed public attempt IDs, prompts, answers and outcomes from the old prefix, plus any earlier summary. The retained tail, private continuation, Store and Provider are not passed. A successful result carries bounded text, the cut and its source digest; it is not a paid result or permission to insert text into context. [Runnable example](../../examples/sdk-host/examples/prefix_outline.rs).

CompactionPolicy (default Ask, Auto requires explicit paid authorization and a verified known destination window) produces a pure CompactionPlan whose complete public evidence is bounded and SHA256-bound to the current Session head, never provider-private thinking or a restored tool grant. Actual tool-free generation reuses the existing SummaryExecutor and a trusted SummaryJournal. SessionCursor optional backend-neutral compaction_journal/apply_compaction/compaction_ready returns fail-closed for unsupported backends. JSONL append-only begin/settlement/CAS preserves all raw TurnFinished data; successful existing summary can apply after restart without another provider call, unknown paid outcomes block inspection. Full SQLite retains existing ContextFlow. Both native full and JSONL-minimal CLI call the same aw::jsonl_compaction helper for JSONL mode.

AgentOptions.retry uses the distinctly exported PreDispatchRetryPolicy (0..=2 extra attempts; default 0), separate from the full SQLite store's own RetryPolicy. Every provider attempt has its own durable InvocationStarted/Finished ordinal. Error::BeforeDispatch from a TRUSTED Rust adapter positively attests no dispatch bytes, permitting an explicit bounded retry with exact same actor/model/account; generic Transport/Timeout/HTTP or streamed fragments NEVER satisfy that predicate. Current standard HTTP transports do not promise no-dispatch retries; the option is primarily for adapters with a real preflight guarantee. No auto-replay of tool effects or hidden model/account rerouting.


---

## Model-directed read and trusted Bash waves (R9 follow-up)

AgentBuilder::tool_policy(ToolPolicy) now defaults to resource ceilings of 16 concurrent reads/Bash Process effects and model-driven selection, with an absolute bounded maximum of 128. Model scheduling is signaled by optional per-tool boolean parallel:true, never an authority grant; omitted/false means serial. The same host-owned ToolPolicy and portable TurnMachine enforce absolute source grants, durable intent-before-effect and ordered factual receipts. Agent::set_max_parallel_reads and Agent::set_parallel_bash remain trusted SDK-level constraints; default Bash concurrency does **not** grant Bash execution, which still requires an explicit trusted host tool grant.

Source grant/actor/site/epoch and provider binding are rechecked after durable intent and before results are disclosed. Results and after_tool hooks are processed in proposal order. The canonical full/minimal native CLI uses --tools-parallel model|off, --tools-parallel-limit 16 by default and optional stricter read/Bash limits. Current native read schemas expose parallel:boolean for read, ls, grep and bread, and the trusted Bash/PowerShell schema also exposes it; mutations are serial
barriers. Current native schemas additionally expose dotlink's shell input
options, conditional atomic write preconditions and bounded discovery knobs. Earlier builds also advertised a separate find tool; recursive ls supersedes it. The alloc-only kernel still has zero Tokio/OS dependencies; aw-embedded stays explicitly host-driven and sequential. Result bytes are apportioned across the existing 1MiB context/trace cap and are explicitly marked truncated rather than rejecting all 16 small calls because of imaginary maximum-size outputs. See [accepted history](../archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md).

---

## R8 real shared portable Agent turn — std and embedded (2026-10-10)

The full and JSONL-minimal standard aw Agent now enforces the exact bounded aw-agent-kernel::turn::TurnMachine for model-round ordering, duplicate tool-call IDs, whole-batch admission, journal-before-effect, current authorization after journal, receipt-before-continuation and unsafe-effect reconciliation. Its Agent::portable_trace() exposes the last turn's data-free ephemeral Event sequence for diagnostics/conformance; it never restores or persists permissions or model context.

A separate aw-embedded crate (--no-default-features --features alloc) is a real host-driven no_std+alloc adapter using **the same** TurnMachine, not a clone of the hosted loop or another ToolPolicy/credential engine. The host supplies exact actor/site/source/effect Grant, schema validation, authenticated model transport, synchronous tool callbacks, secure nonce, monotonic clock and durable append+flush; it explicitly advances start/model_step/tool_step and receives typed Progress, errors and bounded messages. Model/typed-tool work cannot begin on construction. Missing clock, entropy, journal or tool grant fails closed; unknown/write/process intent requires inspection after an ambiguous failure. The host must enforce timeouts inside its blocking port callbacks.

Independent aw-embedded-example is a no_std fake firmware consumer that executes an actual provider→tool→receipt→answer turn. the removed aw_r8_embedded_smoke helper compiles both core-only and alloc cuts for wasm32v1-none, links the final no_std module with a **temporary host-owned allocator/panic handler**, checks that it imports **zero functions**, and runs that module in Node WebAssembly. crates/aw-agent-core/tests/portable_embedded_parity.rs compares an independently driven embedded event trace with an actual standard Agent provider/tool/journal invocation and checks failed receipt no-replay. Tested compiler/target and module digest are reported separately; neither these tests nor static musl establish a production native ELF/C-ABI/cross-toolchain firmware certification. No std/Tokio/HTTP, SecretStore, SQLite or libc import is added to the kernel or embedded crate.

See [accepted history](../archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md) and [independent no_std host example](../../examples/sdk-embedded/README.md). Hosted MCP/provider/UI/Session capabilities remain standard Rust; optional firmware work is tracked separately.

---

## Current R1 portable capability kernel (2026-10-09)

aw-agent-kernel is a core-only no_std library with an optional alloc tier and std as its default. It defines bounded borrowed capability descriptors (name/source kind/host-issued epoch/effect), immutable catalog validation and exact actor/site/source/revision/effect grants. The existing std aw-agent-core ToolRegistry and ToolPolicy consume **the same kernel predicate** for trusted-host and externally sourced Tool registration. This does **not** make aw-agent-core no_std; Tokio remains the standard async host.

Trusted Rust hosts may call Agent::register_source_tool(tool, ToolSource) without granting it. Agent::permit_registered_source_tool(actor, name, expected_source) grants only the exact registered origin/epoch/effect and current site; Agent::revoke_registered_source_tool removes that grant for subsequent work. Regular AgentBuilder::tool and register_host_tool remain explicit trusted-host actions. Source names and metadata never grant permission. ToolSpec is frozen when registered and used for both model disclosure and pre-effect receipts.

The independent `aw-kernel-embed-example` is a core-only capability consumer; `aw-embedded-example` separately drives the shared alloc TurnMachine. Neither example grants production host capabilities.

## R5a MCP SDK integration (2026-10-09)

Standard Rust consumers can depend on aw-mcp as an optional external-tool host layer. The official rmcp 3.5.0 client handles stdio/Streamable HTTP 2026/2025 negotiation, while aw-agent-core remains the only Agent ToolRegistry and effect/journal executor. aw_mcp::Options::parsed validates explicit server/grant selection; aw_mcp::inspect returns bounded ungranted names; aw_mcp::attach registers remote Tool objects through Agent::register_source_tool and permits only exact host-selected grants through Agent::permit_registered_source_tool. Local JSON Schema validation occurs before every tools/call; non-text/interactivity require future media adapters. All rmcp/transport/Reqwest crates remain std-only, never dependencies of core-only aw-agent-kernel. See [accepted history](../archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md).

## R5b deprecated SSE transport SDK boundary (2026-10-09)

aw-mcp::Options adds --mcp-sse for explicit old MCP 2024-11-05 two-endpoint compatibility. The transport-only bridge feeds standard rmcp AsyncRwTransport and ClientLifecycleMode::Initialize with protocol version V_2024_11_05. The canonical Agent ToolRegistry/authorization/journal remain unchanged. Untrusted server-announced POST URIs must match scheme/host/port; transport/HTTP/TLS/stream tasks stay entirely in standard Rust aw-mcp. R5a modern HTTP and stdio remain independent and neither retries uncertain effects. See [accepted history](../archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md).

## Hosted Agent and journal boundary

The core owns tool-free summary execution and ordered context; the store owns source plans, immutable artifacts and exact application. Account/identity and personal-device boundaries remain explicit. The core contains no HTTP, SQLite, filesystem or renderer implementation.

For a tool-free side question or generated title, call
`agent.run_auxiliary(&selection, AuxiliaryPrompt { kind, prompt, max_output_bytes, timeout }, &journal, cancel)`.
Supply the original auxiliary journal for the target. Fixed Prompt hooks see
authorized public context before intent; selected hooks run after admission.
Cancellation during preparation creates no attempt. Even without hooks, a complete
reply must pass the original journal’s disclosure check before settlement. If access
was withdrawn, the executor withholds the text and retains reported usage. Check
`AuxiliaryResult.outcome` before using the text. If cancellation arrives during a
successful `finish`, the caller gets `Error::Cancelled` but the receipt is complete:
inspect it rather than retrying. Title publication is separate.

A private host can capture `agent.live_auxiliary_context(&selection)?` before starting a foreground Turn. The handle borrows the committed history through a weak reference and pins the effective provider selection. At the original Turn's `Started` event, bind an `aw_store::AuxiliaryJournalHandle::for_active_turn` to the same Session handle, native Turn ID and provider identity. Run a side prompt with `live.run(original_prompt, side_prompt, &journal, cancel)` while the Agent is busy. Supply the admitted foreground text. For another question on the same source, `journal.new_attempt()` gives it a separate operation ID at admission. The side attempt uses committed public history and that text, omits pending context for future Turns, and records its provider usage separately. The web owner checks the original source before returning a cached answer. [Stock owner](../../src/web/side.rs)

Policy admission uses the caller's authenticated grant and the host's deterministic rules. Historical model-backed policy facts retain their original state for inspection. An application that wants model advice can request an ordinary Agent Turn and present the answer to its own decision maker. An Agent answer grants no permission to act.

## Phase 11 — same API shape, tighter boundaries

Current code preserves the same headless Agent/provider/tool/journal architecture and wire/schema versions. The [accepted history](../archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md) adds sticky sink errors, post-intent account/source revalidation, summary invocation consistency checks and post-hook publication revalidation. A callback rejection now remains a failure even if a custom Provider incorrectly ignores it. Chat invocation records can report `stream_rejected`; do not interpret that as completion or verified billing. Summary failures expose no partial candidate.

Standalone SummaryExecutor registrations now obey the same extension name/count/uniqueness rules as AgentBuilder. Invalid/duplicate names that previously slipped through the standalone path now fail at construction. Compiled hooks/providers/journals remain trusted code, not a sandbox; denying output cannot undo external effects.

No SQLite, HTTP, filesystem, IPC, browser, new model loop or credentials are added to aw-agent-core. The new validation/CI utilities are development tooling, not native startup dependencies. Run `cargo test --locked -p aw-agent-core --test hardening` on a real host. [Source-bound acceptance](../plans/TODO-SPEC.md) records precisely which compiler/consumer/fixture steps actually pass.

## Phase 10 / 0.11.0 — summary and ordered-context SDK

Core context dependencies provide SHA-256 utilities, not a database/HTTP/UI implementation.

`ContextBlock` identifies Import or Compaction and its insertion index, source node/artifact, text and exact dependency refs. `HistoryState` version2 retains completed/unsuccessful attempts and ordered blocks; legacy version1 must contain no blocks. The host obtains an authorized projection from the store, never from client-authored grant metadata. `TurnJournal` adds defaultable `validate_context`, `validate_context_as`, `additional_context` and `requires_output_gate` hooks; the SQLite journal implements source/account checks, one-shot consumption and derived-output fencing.

`SummaryInput` describes an immutable store plan, focus, materialized evidence, complete dependency manifest and bounds. `SummaryExecutor::execute(selection, input, journal, cancellation)` uses the **requester's** permitted account; it invokes no tools and no main Agent prompt. `Agent::summary_executor()` carries the existing trusted extensions. `Extension::before_summary` defaults to the before-prompt gate on the focus; `after_summary` can deny candidate publication. Native hooks are trusted and cooperative, not isolated arbitrary plugins.

`SummaryJournal::{authorize,begin,finish}` commits intent and outcome separately from conversation nodes. `InvocationContext.purpose` defaults to Chat and has a Summary variant binding the exact message digest and sources. Embedders adding explicit struct literals must set purpose; use the source examples and pre-1.0 migration notes. Provider and journal implementations must not infer cross-source permission from the presence of a destination ID.

Store APIs: `context_target`, `context_prepare`, `context_plan`, `summary_journal`, `context_generation_status`, `context_operation`, `context_manual`, `context_artifact`, `context_apply`, `context_application`, `context_pending`, `context_discard_pending`, and owner-only `context_grant_read`. Plan/operation/artifact types and `PrepareContext`, `Selection`, `ApplyContext`, `ApplyMode` are re-exported from `aw-store`. Applications perform SQLite management off the async renderer. After a summary, reload current history/next ID before another ordinary Agent prompt.

```sh
cargo run --locked -p aw-context-example
cargo test --locked -p aw-agent-core --test context_flow
cargo test --locked -p aw-store --test context_flow
```

The [independent consumer source](../../examples/sdk-context/src/main.rs) is a complete fake-provider/in-memory-SQLite example without the CLI/server. [Detailed contract](CONTEXT-FLOW-IMPLEMENTATION.md) and real-binary host harness define the required real-host evidence. None of these Rust commands were executed in the authoring environment.

## Libraries and boundaries

| Crate | Responsibility | Excludes |
|---|---|---|
| `aw-identity` | Bounded validated internal roster and qualified principal names; not a login or permission check. | Agent, HTTP, SQLite, filesystem, Tokio and UI. |
| `aw-agent-core` | Sole model/tool loop; accounts and extensions; journal/events; InvocationContext and delegated-adapter declaration. | HTTP, files/processes, SQLite, IPC, UI and provider keys. |
| `aw-providers` | Concrete Ollama/OpenAI-compatible local HTTP/config/secret resolution. | UI/store/remote key upload. |
| `aw-inference` | Explicit Bridge/DeviceWorker, mutual link auth, finite grants, private ledger and stream schema. | Concrete HTTP providers, model tool execution, SQLite, UI. Includes deliberate local file/Unix I/O. |
| `aw-client` | Typed same-UID owner client and bounded framing. | Agent loop, provider config, tool execution, database and renderer. |
| `aw-tools`, `aw-store` | Existing explicit effects and durable owner history. | Secret restoration from transcript. |
| `aw-workspace` | Pure layout/editor model. | Execution/transport implementation. |
| `aw-git`, `aw-terminal`, `aw-surfaces` | Existing human review/terminal services and controlled surface composition. | Another model loop or inference account resolver. |

`aw-cli` composes these into the same binary. The `device` feature is compiled by default but starts no listener/worker for ordinary inline usage. A headless embedding application can link core without HTTP/device crates, or explicitly supply its own provider and independent journal.

## Identity-aware provider invocation

```rust
use aw_agent_core::{InvocationContext, DelegatedBinding};

// InvocationContext supplied by the native loop, not an untrusted UI field:
// scope: Option<InvocationScope { session_id, branch_id }>
// turn_id, ordinal, identity: InvocationIdentity
// DelegatedBinding { account_id, executor_id }
```

`Provider::invoke(context, messages, model, tools, sink)` defaults to the prior `stream_tools` implementation. Local providers need not implement a new transport. A delegated Bridge overrides it and refuses unscoped legacy `stream` calls. The actual session journal's `invocation_scope()` defaults to None for old/custom memory hosts; the SQLite handle returns its stable session and branch. The Agent records the existing model-start intent before polling the provider.

`ProviderAccounts::register_delegated(descriptor, adapter)` is a trusted host API: it validates a personal/user-device descriptor, verifies the adapter's declared account/executor match and refuses local-executor labels or replacement accounts. `Provider::delegated_binding()` is a declared native contract, not cryptographic proof. The ordinary register path rejects remote or delegated handles rather than silently treating them as locally held secrets.

Each submitted prompt still uses `ProviderAccounts::select(actor, account, model)` and `Agent::prompt_as`. A host must authenticate and authorize the actor/session/context first. Shared history and peer co-editing confer no provider authority. Existing normal registration/revocation and before-prompt/tool hooks remain.

## Owner embedding

Inside a running Tokio context, a trusted host can explicitly load a private link, bind the private listener and register its adapter:

```rust,no_run
# async fn attach_personal(mut_agent: &aw_agent_core::Agent, path: &std::path::Path) -> aw_agent_core::Result<()> {
let link = aw_inference::LinkConfig::load(path)?;
let (bridge, listener) = aw_inference::Bridge::bind(&link, mut_agent.actor())?;
mut_agent.provider_accounts().register_delegated(bridge.descriptor()?, bridge)?;
let stop = aw_agent_core::CancellationToken::new();
// A production host retains the stop token and JoinHandle and settles shutdown.
let _task = tokio::spawn(async move { listener.run(stop).await });
# Ok(()) }
```

The adapter has no provider key or endpoint. It enqueues only within a live authenticated device session. A missing/disconnected worker is a failure, not another account. Model/tool effects remain in the existing Agent; the Bridge returns completed proposals, not privileged instructions.

## Device embedding

```rust,no_run
# async fn device(provider: std::sync::Arc<dyn aw_agent_core::Provider>,
#     grant: &std::path::Path, receipts: &std::path::Path,
#     local_profile_digest: &str, socket: &std::path::Path,
#     key_file: &std::path::Path) -> aw_agent_core::Result<()> {
let mut worker = aw_inference::DeviceWorker::open(
    provider, grant, receipts, local_profile_digest,
)?;
let key = std::sync::Arc::new(aw_inference::private::key(key_file)?);
worker.connect(socket, key, aw_agent_core::CancellationToken::new()).await
# }
```

The application injects a locally configured provider, including the requested output-token cap. A custom Provider is trusted code; DeviceWorker cannot prove it honored that cap or where it physically ran. The CLI performs local profile/grant consistency checks and never constructs a provider from incoming link JSON.

A private ledger owns its lock for the worker lifetime. Receipt metadata can be inspected without executing anything. The optional ready observer runs after reciprocal handshake and supplies no prompt, secret or authority; it cannot serve as a policy gate or attest billing. `run_stream` is an advanced confidential-transport/test seam, not permission to put this protocol on unencrypted public TCP.

## Continuation, failure and consumer compatibility

Private provider continuation stays on the device behind a bounded opaque same-turn/public-block handle. It is neither stored as normal history nor leaked as a model explanation. A missing/restarted continuation fails rather than recreating one under another model/account. Context size is rechecked with the restored private data before dispatch.

`InvocationContext` and `TurnJournal::invocation_scope` are additive source APIs. New strict serialization fields/types and new default features are pre-1.0 changes; pin the repository revision. Existing `Turn` usage/outcome remains provider-reported and can be unknown. A Result::Ok Turn can still be Failed/Cancelled/Incomplete. Process/client disconnection does not imply remote vendor cancellation or external rollback.

The independent `aw-inference-example` links core + inference but not app/provider/tools/UI. No arguments initialize no transport. `--run-fixture` explicitly runs an in-memory fake provider plus a private test ledger, never an LLM or an external model endpoint.

```sh
cargo test --locked --workspace
cargo run --locked -p aw-inference-example -- --run-fixture
python3 the removed check_sdk_boundary helper
cargo doc --locked --workspace --no-deps
```

Consult the release-readiness TODO for executed and unfinished gates. [Device contract](DEVICE-INFERENCE.md) · [Protocol](DEVICE-PROTOCOL.md) · [Local owner/client](LOCAL-OWNER.md) · [State](STATE.md) · [Git workflow](GIT-WORKFLOW.md).

## Phase 9 / 0.10.0 — identity SDK and private participant controllers

`aw-identity` adds validated `Roster`/`Participant` names and `internal:<realm>:<id>`. It depends only on Serde/thiserror; no Tokio, Agent, authentication transport, HTTP, filesystem, subprocess or database. `Roster::principal` maps a trusted directory entry; it does NOT authenticate a user. The independent `aw-identity-example` prints a labeled fixture and opens nothing.

The optional application API `aw::web::team::serve(roster, Vec<ParticipantRuntime>, address, stop)` owns the actual invite/cookie gateway. Each supplied runtime must match its roster principal and owned persistent session and have no exposed tools. The stock CLI factory supplies no arbitrary extensions or surfaces. Native embedding code remains trusted and is not sandboxed by a roster type.

The core now supports `AgentBuilder::delegated_account(descriptor, actor, owner_executor)` for an explicitly nonlocal personal default. It uses `register_delegated` validation, not an arbitrary execution-location label or fallback provider. `set_model` on that path selects only pregranted models and cannot widen or revive a revoked account. Existing `account()`/local-provider behavior and the one shared model/tool loop remain.

Per-person controllers have separate `Agent` state and registries while sharing the existing SQLite owner and, where explicitly configured, common stateless HTTP provider clients. Request cookies select the participant before any actor-bound handler; no prompt field chooses identity. History/default account remains private in the first team mode.

```rust
use aw_identity::{Roster, Participant};
let roster = Roster::new("engineering", vec![
    Participant { id: "alice".into(), display_name: "Alice".into() },
    Participant { id: "bob".into(), display_name: "Bob".into() },
])?;
assert_eq!(roster.principal("alice")?, "internal:engineering:alice");
// A name lookup is not authorization to act as Alice.
# Ok::<(), aw_identity::IdentityError>(())
```

```sh
cargo test --locked -p aw-identity
cargo run --locked -p aw-identity-example
cargo test --locked -p aw-cli --no-default-features --features team
python3 the removed phase9_smoke helper --binary target/release/aw
```

These Rust/real-binary commands require host execution. [Team identity](TEAM-IDENTITY.md) · [Protocol](TEAM-PROTOCOL.md) · [Build status](BUILD-STATUS.md).
