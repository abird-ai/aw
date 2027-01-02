# aw-mcp

MCP adapters for AW. The default crate consumes external MCP servers over stdio
and Streamable HTTP. The optional `server` feature exposes an existing,
authenticated AW control service to an MCP client over an explicit local
connection. Both paths reuse the original tool and execution owners.

## Connect to one server from Rust

[Choose Tools, prompts and exact resource URIs independently](../../.agents/docs/SDK.md#select-mcp-capabilities-independently).
Use `Mcp::http` or `Mcp::from_options`, then `connect` or `connect_in`.
The returned handles share one peer. Resolving a prompt neither modifies
Agent history nor invokes a model. [Local stdio test](tests/connected.rs).

## Inspect a running Linux owner over stdio

Start the owner with `aw agent --server-control --server-socket "$SOCKET"` and its usual Session and tool options. Discover the Agent once and save its canonical ref. Configure your MCP client to run `aw mcp attach` with that socket and the saved ref.

```sh
origin=$(aw attach --server-socket "$SOCKET" --attach-control-origin)
aw mcp attach --stdio --server-socket "$SOCKET" "$origin"
```

The adapter connects to the existing private same-user socket. The owner keeps the Store, JobManager, provider and tools. Use MCP `tools/list` to discover the permitted subset of `aw_system_describe`, `aw_jobs_list`, `aw_jobs_get`, `aw_jobs_read` and `aw_operations_get`. List the original Turn’s Jobs, pass a listed Process or Graph root to `aw_jobs_get`, and use its version for a later conditional read. For binary output, request `encoding: "base64"` when the read schema offers it.

Inspect can look up a source registration, subscription, cancellation, stdin or ACK receipt by its original operation key. Reading a page leaves the consumer’s delivery credit untouched. A Session or branch change that replaces the executing Agent retires the attachment. If the owner restarts, open a new MCP session using the saved Agent ref. Each MCP session stays pinned to the owner instance it first verified. With Agent observation selected, Inspect also exposes the bound Agent’s Job snapshot as a resource. [Stock owner and runnable consumer](../../examples/sdk-client/README.md#copy-a-finite-output-stream)

### Page the bound Agent's Turn history

Start the owner with `--server-control --server-control-turn-history`. Select history on an Inspect or Work connection.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-turn-history "$origin"
```

Call `aw_jobs_list` with `{"scope":"turns","ref":"<bound Agent>","limit":16}`. Resume a saved `next_cursor` as `cursor` on that live owner. The first page fixes which Turns can appear. A fresh listing includes later admissions. For a listed Turn’s status or original harness selection, enable Turn observation on the owner and select its exact ref with `--mcp-turn`. When finite child listing is available, the same tool’s schema also accepts the finite Turn request. [Runnable workflow](../../examples/sdk-client/README.md#page-the-bound-agents-turn-history)

### Page a private child’s Turn history

Enable `--server-control-child-history` alongside `--server-control` on the running Linux owner. Attach Inspect at the original parent with the saved creation key.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile inspect \
  --mcp-child-history "$CREATE_KEY" "$origin"
```

Call `aw_jobs_list` with `scope: "turns"`, the exact child `ref` from its input schema, and a `limit` of 1–64. Save the returned `next_cursor`. After reconnecting to the same live parent and child, pass it as `cursor` to continue the original listing. A new listing includes Turns admitted since the first page. The catalog also offers discovery and the parent’s receipt lookup. Reading a listed Turn’s answer requires a separate Turn observation grant.

### Discover the bound Agent’s active Turn

Start the owner with `--server-control --server-control-agent` and select its Agent snapshot on an Inspect or Work attachment.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-observe-agent "$origin"
```

Call `aw_jobs_get` with `{"ref": "<saved origin>"}`. On Inspect, `resources/read` for `aw://origin/job` returns the same authorized snapshot. Use the tool for conditional reads. When a readable Turn is running, append `/t:` and the returned decimal string `value.agent.active_turn` to `value.agent.agent_ref`, then save that exact ref. An idle Agent omits `active_turn`. To wait for a change, pass the Agent snapshot’s opaque `version` as `after` with an optional `wait_ms`. To inspect or cancel the discovered Turn, open an attachment selecting it with `--mcp-turn` and the corresponding owner permissions. [Rust and MCP workflow](../../examples/sdk-client/README.md#discover-the-active-turn)

### Observe a selected Turn

Enable `--server-control-turns` on the running Linux owner. Give Inspect or Work the saved canonical ref of an existing Turn on that Agent.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-turn "$TURN" "$origin"
```

The adapter checks that the original owner can observe that Turn before publishing its exact ref in `aw_jobs_get`. Read its snapshot, save the opaque `version`, and pass it as `after` on a later read or bounded wait. On reconnect, select the same Turn and reuse its saved version. The snapshot's `value.admitted_harness` reports the original Turn's recorded selection under current read authority. Other selected Jobs can share the connection.

To cancel a foreground Turn, enable `jobs.cancel` in the owner's `--server-control-writes` and select it separately on a Work connection.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work \
  --mcp-turn "$TURN" --mcp-writes jobs.cancel "$origin"
```

When the `aw_jobs_cancel` schema includes the selected Turn, pass its exact `ref` and a fresh, saved `operation_key`. The owner applies the request only to the named Turn. Look up a lost reply with `aw_operations_get` using the same key. An applied receipt records delivery. Read `value.job.observation.status` through `aw_jobs_get` to observe the outcome.

### Register and observe an alarm

On the running Linux owner, `--server-control-register-alarm` enables registration and `--server-control-alarms` enables observation. Each requires `--server-control`. To register through MCP, select the constructor on a Work connection.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work \
  --mcp-register-alarm --mcp-writes none "$origin"
```

Call `aw_alarm` with the exact existing `turn`, an `at` deadline in UTC Unix milliseconds as a decimal string, and a saved `operation_key`. Omit `wake` or set it to false. The owner's clock settles the alarm. Recover its original Job `ref` after a lost response by passing the saved key to `aw_operations_get`.

An Inspect or Work connection can select that alarm by its registration key. The adapter verifies the receipt and current observation authority before including the exact Source Job in the `aw_jobs_get` schema.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-alarm "$ALARM_KEY" "$origin"
```

Pass the recovered `ref` to `aw_jobs_get`, then compare the returned `version` using `after` and a bounded `wait_ms`. For a changed snapshot, read `value.job.observation.state` to see when the clock moves the alarm from `waiting` to `completed`. A connection may also select an independent directory watch with `--mcp-watch`. Each subsequent call rechecks current authority on the owner. [Rust and MCP consumer workflow](../../examples/sdk-client/README.md#resume-an-alarm-by-its-saved-key)

### Cancel a selected alarm

On an owner with `--server-control-alarms`, include `jobs.cancel` in `--server-control-writes`. A Work client selects both the alarm registration key and the cancellation write.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work \
  --mcp-alarm "$ALARM_KEY" --mcp-writes jobs.cancel "$origin"
```

When the `aw_jobs_cancel` schema includes the alarm's exact Job `ref`, pass that ref and a fresh, saved `operation_key`. After a lost reply, look up the cancellation key with `aw_operations_get`. A deadline can fire while a cancellation is in flight. Read `value.job.observation.state` with `aw_jobs_get` to learn whether the alarm was cancelled or the clock completed it. Owners that only support alarm observation continue to expose the selected alarm through `aw_jobs_get`.

### Register a directory watch with attached Work

Start the owner with `--server-control --server-control-register-watch` and its native scoped `read` grant. Select the constructor on the Work connection. Job writes and replay have independent selections.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work \
  --mcp-register-watch --mcp-writes none "$origin"
```

Call `aw_fs_watch` with a saved `operation_key`, the exact `turn` of this Agent, and a directory filter such as `"path":"src","on":["create","modify","remove","rename"],"recursive":true`. Omit `wake` or set it to false. A successful registration returns the Job ref, `stream.subject`, and `stream.after`. If the response is lost, reconnect and call `aw_operations_get` with the saved key. An Inspect client can use that key to select the stream when the owner also enables watch replay. [Rust consumer and owner setup](../../examples/sdk-client/README.md#drain-a-directory-watch-into-sqlite)

### Replay a directory watch with attached Inspect

Start the owner with `--server-control --server-control-watch-events` and the original file read grant. Give the MCP client the operation key that registered the standing directory watch. Inspect and Work accept the same selection.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-watch "$WATCH_KEY" "$origin"
```

The adapter recovers the watch receipt from the issuing Agent and checks current read authority with an empty `now` baseline at startup. The application keeps its saved checkpoint. `tools/list` gives `aw_events_read` an exact `subject`. Use `stream.after` from the receipt for the first read. Save the response's `next` with the work you commit and reuse it after reconnect. The original owner checks the current watch authority on every read. [Rust consumer of the same subject](../../examples/sdk-client/README.md#drain-a-directory-watch-into-sqlite)

### Observe and cancel a selected directory watch

On a lifecycle-capable owner, `--mcp-watch "$WATCH_KEY"` also selects the watch’s Source Job for `aw_jobs_get`. Pass the `ref` from the registration. Save the response’s `version` for a bounded conditional read with `after` and `wait_ms`. To retire the watch, include `jobs.cancel` in the owner's `--server-control-writes` and enable it on a Work connection.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work \
  --mcp-watch "$WATCH_KEY" --mcp-writes jobs.cancel "$origin"
```

Call `aw_jobs_cancel` with that Source Job ref and a fresh, saved `operation_key`. After a lost reply, use `aw_operations_get` with the cancellation key. Read the terminal state through `aw_jobs_get`. `aw_events_read` can drain facts committed before cancellation. The cancellation schema includes the selected watch and any other eligible targets selected on that connection. [Runnable workflow](../../examples/sdk-client/README.md#observe-and-retire-a-directory-watch)

### Deliver changes from a selected watch

Start the owner with `--server-control --server-control-watch-events --server-control-writes events.subscribe` and the original native `read` grant. Give the Work connection the operation key that registered the watch.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work \
  --mcp-watch "$WATCH_KEY" --mcp-writes events.subscribe "$origin"
```

In `tools/list`, the `aw_events_subscribe` schema fixes `subject` to the registered change stream and `recipient_ref` to this Agent. Pass those values with a saved `operation_key` and `enabled: true`. Add `once: true` for one occurrence. Use a new key with `enabled: false` to withdraw. After a lost reply, call `aw_operations_get` with the update's key. The foreground owner records a durable EventInput for the recipient. Use `aw_events_read` from the consumer’s saved checkpoint for filenames and catch-up. [Rust and MCP workflow](../../examples/sdk-client/README.md#deliver-future-changes-to-the-issuing-agent)

### Prepare a harness for a private child

Include `harnesses.prepare,agents.create` in the persistent owner’s `--server-control-writes` and enable `--server-control-create-harness`. Open a Harness connection to the saved parent origin.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile harness \
  --mcp-writes harnesses.prepare "$origin"
```

Call `aw_harnesses_prepare` with a saved `operation_key` and either a full `definition` or a visible `from` revision plus `changes`. After a lost reply, reconnect to the same origin with `--mcp-profile harness --mcp-writes none` and call `aw_operations_get` with the preparation key. Its receipt identifies the published revision and digest.

On a separate Work connection, select `--mcp-writes agents.create --mcp-create-harness` and pass that revision as `harness_revision` to `aw_agents_create` with a fresh creation key. To start the child with a task, select `--server-control-create-task` on the owner and `--mcp-create-task` on Work. The child uses its own installed components, provider, and tool grants. [First-Turn recovery](../../.agents/docs/LOCAL-PROTOCOL.md#recover-the-first-turn-of-a-private-child)

### Inspect and compare prepared revisions

Enable `--server-control --server-control-harness-reads` on the persistent owner. To inspect saved revisions with all writes disabled, select `--server-control-writes none` and use the original parent origin for the Harness connection.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile harness \
  --mcp-writes none "$origin"
```

Recover a preparation with `aw_operations_get` and its saved key. Pass the receipt’s `revision` to `aw_harnesses_get` to read the normalized definition and check its digest. To compare two saved revisions, pass their refs as `before` and `after` to `aw_harnesses_diff`. The result names changed fields, setting keys and logical components whose pins or dependencies changed. The original Store checks disclosure for both revisions in one snapshot. These reads also work after reopening the same Session.

### Find private candidates for the bound Agent

Enable `--server-control --server-control-harness-list` on the persistent owner, then attach to the saved origin with `--mcp-profile harness --mcp-writes none`. Call `aw_harnesses_list` with `{"limit":16}` to recover candidate refs when the original prepare keys are unavailable. The result names the bound `scope_agent_ref` and gives the caller’s private `revision` and `digest` pairs in ascending digest order. An explicit scope must name that same Agent.

Pass a non-null `next_after` as `after` on the next call. Each page reads current metadata and accepts a limit of 1–128. Restart from the beginning to include new candidates sorting before your saved digest. Enable `--server-control-harness-reads` separately to inspect or compare the definitions.

### Create a private Agent on the running owner

Start the persistent owner with `--server-control --server-control-writes agents.create`. Give the Work attachment the saved parent Agent ref and select creation on that connection.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work \
  --mcp-writes agents.create "$origin"
```

Call `aw_agents_create` with a saved `operation_key` and an optional `title`. The new Agent uses private access, the parent's Project and the owner's automatic Sandbox, with no initial Input. If the response is lost, reconnect to the same origin and use `aw_operations_get` with that key. The applied receipt contains the published Agent ref. The lookup also works on Inspect under current authority. [Local protocol](../../.agents/docs/LOCAL-PROTOCOL.md#create-a-private-agent-and-recover-its-receipt)

For an initial Input, add `--server-control-create-task` on the owner and `--mcp-create-task` on the Work connection. Its `aw_agents_create` schema then accepts `task`. Use the creation key with `aw_operations_get` to recover the child and its initial Input receipt.

To follow the initial Turn while it runs, enable `--server-control-child-turns` on the owner and select the creation key on Inspect or Work. The attachment becomes available when the original journal admits that Input. Call `aw_jobs_get` with the exact Turn ref from its tool schema. During execution, `value.job.observation.status` is `running`. Use the snapshot’s `version` as `after` with a bounded `wait_ms` to follow changes, then read the completed answer under current authority.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" \
  --mcp-child-turn "$CREATE_KEY" "$origin"
```

### Inspect a private child before its first Turn

Enable `--server-control --server-control-child-agents` on the persistent owner. Select the saved creation key at the original parent.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile inspect \
  --mcp-child "$CREATE_KEY" "$origin"
```

Call `aw_jobs_get` with the exact child `ref` from the tool schema. The Agent snapshot includes its current `selected_harness`. For a bound child, use the returned `binding_revision` as the expected revision on a separately selected activation connection. Save `version` for a conditional read using `after` and `wait_ms`. This read works for a taskless child and on a same-Session reopen with writes disabled. The connection also offers `aw_system_describe` and the parent’s `aw_operations_get`.

### Change a private child’s harness between Turns

Include `harnesses.activate` in the owner’s `--server-control-writes`. Select the child created with the saved key on a Harness attachment to its original parent.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile harness \
  --mcp-writes harnesses.activate --mcp-child "$CREATE_KEY" "$origin"
```

Call `aw_harnesses_activate` with the child’s exact `agent_ref` from the tool schema, the prepared `revision`, the current `expected_binding` as a decimal string, `boundary: "next_turn"`, and a new saved `operation_key`. The original child worker applies a compatible revision between Turns. The receipt returns its revision, digest and new binding revision. A stale expected binding conflicts. After reply loss, use `aw_operations_get` at the original parent with the **activation key** to recover that receipt. A separately authorized follow-up Input can then run with the replacement. Its settled Turn reports the revision it used.

### Send follow-up work to a private child

Enable `--server-control --server-control-writes agents.send --server-control-child-send` on the parent owner. Use the original creation key to select the child on MCP Work. Save a **new send key** before submitting each follow-up.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work \
  --mcp-writes agents.send --mcp-child "$CREATE_KEY" "$origin"
```

Call `aw_agents_send` with the child’s exact `agent_ref` from the tool schema, the new `operation_key`, and `text`. A fresh send uses the child’s live worker. After a lost reply, `aw_operations_get` at the original parent with the send key returns the submission receipt. An exact replay returns that same submission. After shutdown, an explicitly authorized replay of the original create can reopen the child for fresh work.

To observe the follow-up as soon as its Input is admitted, enable `--server-control-child-turns` and supply **both keys** on Inspect. `aw_jobs_get` uses the same Turn ref while the child runs and after it settles. It returns the admitted harness and any answer visible to the caller. While the Input is pending, use `aw_operations_get` with the send key to inspect its queue state.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile inspect \
  --mcp-child "$CREATE_KEY" --mcp-child-send-turn "$SEND_KEY" "$origin"
```

### Resume a pending follow-up after owner restart

Reopen the same parent with `--server-control --server-control-writes agents.create,agents.send --server-control-child-send` and the original harness selection. Recover the send receipt at the parent. If it is pending, restore the worker by replaying the original taskless creation. Select the original follow-up on a new Work attachment.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work \
  --mcp-writes agents.send --mcp-child "$CREATE_KEY" --mcp-resume-pending "$SEND_KEY" "$origin"
```

The `aw_agents_send` tool schema fixes both `agent_ref` and `operation_key`. Call it with the original text and optional revision precondition. The owner can claim that unedited Input when queue ordering selects it. Attachment and receipt lookup are read-only. Use the same send key on Inspect to observe its admitted Turn.

### Cancel an admitted private child Turn

Enable `--server-control-child-cancel` and include `jobs.cancel` in the Linux owner's `--server-control-writes`. Attach Work at the original parent. For the initial task, use its creation key.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work \
  --mcp-writes jobs.cancel --mcp-child-cancel --mcp-child-turn "$CREATE_KEY" "$origin"
```

For a follow-up, supply the creation key and the original send key.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work \
  --mcp-writes jobs.cancel --mcp-child-cancel --mcp-child "$CREATE_KEY" \
  --mcp-child-send-turn "$SEND_KEY" "$origin"
```

Save a new cancellation key, then call `aw_jobs_cancel` with that `operation_key` and the exact Turn `ref` from its tool schema. After reply loss, `aw_operations_get` at the original parent returns the cancellation receipt. Replaying the cancellation key on the original selection leaves subsequent Turns alone. To observe settlement or read the answer, open a separately authorized child Turn reader.

### Submit text to the running Agent

Enable `--server-control --server-control-writes agents.send` on the owner. On the attachment, select `--mcp-profile work --mcp-writes agents.send`. The `aw_agents_send` tool schema fixes `agent_ref` to the attachment's origin. Supply `text` and a saved `operation_key`. Use `aw_operations_get` after a disconnect and `aw_jobs_get` on the settled Input’s exact Turn to read its outcome. [Runnable Rust and MCP workflow](../../examples/sdk-client/README.md#submit-to-the-running-agent)

### Submission Tasks on a running owner

Start a persistent Linux owner with `--server-control --server-control-turns --server-control-writes agents.send,jobs.cancel`. Give the MCP client the socket and the bound Agent ref.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile tasks \
  --mcp-writes agents.send,jobs.cancel "$origin"
```

Declare the Tasks extension on each participating MCP 2026-07-28 request. `aw_agents_send` targets this Agent. `aw_jobs_get` and `aw_jobs_cancel` take exact Turn refs of the same Agent. On a fresh attachment, pass the saved Task ID to `tasks/get` to recover the Input's current disposition. If the submission reply was lost, look up its saved key with `aw_operations_get`. A Session or branch replacement retires access through the earlier attachment. [Task semantics](#submission-tasks-local-stdio-mcp-2026-07-28-only) · [Stock consumer](../../examples/sdk-client/test_owner_resume_run.py)

### Acknowledge output with attached Work

`aw mcp attach` defaults to Inspect. To receive and acknowledge output for the authenticated consumer, select Work explicitly.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work "$origin"
```

When `tools/list` includes `aw_jobs_ack`, request `"for_ack":true` on `aw_jobs_read` with the exact node ref (`/n:1` for a Process). Text and base64 pages share one raw-byte offset. Save the processed bytes, exclusive ending offset and chosen operation key together before using `aw_jobs_ack` with a `through` boundary. Ordinary reads leave credit untouched. An explicit `finish` boundary discards the unread remainder of this consumer’s enrolled streams on a terminal node.

If a delivery reply is lost, reread the same retained range. If an ACK reply is lost, use `aw_operations_get` with the original key. An attached Rust client on the same owner and Agent can recover that receipt with `client.operation(&key)`. The owner’s current grants determine which tools and read parameters appear. [Worked ACK example](#read-and-watch-current-state)

### Cancel a Job or write to stdin with attached Work

Select writes on the owner socket and on each Work connection. Both write selections default to `jobs.ack`. Each accepts a comma-separated subset of `agents.create,agents.send,jobs.ack,jobs.send,jobs.cancel,events.subscribe`, or `none`. The MCP client gets the intersection of its selection, the socket’s selection and the issuing Agent’s native grants. Inspect always exposes reads only.

For example, start an owner that permits stdin and cancellation, then attach an MCP client that may only write stdin. Add the owner’s usual Session, provider and workspace options.

```sh
aw agent --server-socket "$SOCKET" --server-control \
  --server-control-writes jobs.send,jobs.cancel \
  --tools-mode full --tools-allow bash --tools-process-input

# In another terminal, using the saved Agent ref.
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work \
  --mcp-writes jobs.send "$origin"
```

Use `tools/list` to see what this MCP client can call. `aw_system_describe` reports the owner socket’s capabilities. For stdin, start the Process with `background: true` and `interactive: true`. A cancellation client can use `--mcp-writes jobs.cancel` on the same socket.

- For `aw_jobs_cancel`, pass the listed Process or Graph root and a saved `operation_key`. An `applied` receipt means the owner accepted the stop. Use `aw_jobs_get` on the root to observe `settled`.
- For `aw_jobs_send`, pass `mode: "process"`, the Process ref or interactive Graph node, and `input: {"kind":"text","text":"hello\n"}`. Close stdin with `{"kind":"eof"}` and a separate key. After a lost reply, use `aw_operations_get` with the original key. A write with an unknown outcome may have delivered a prefix.

## Serve AW over stdio

With the root product's `mcp-server` feature enabled (included in `full`):

```sh
aw mcp serve --stdio --state-dir STATE --agent-ref AGENT_REF --mcp-profile inspect
aw mcp serve --stdio --state-dir STATE --agent-ref AGENT_REF --mcp-profile work
aw mcp serve --stdio --state-dir STATE --agent-ref AGENT_REF --mcp-profile tasks
```

The command accepts AW's existing provider and local target options and requires
durable SQLite state. With `--agent-ref`, select an explicit `--mcp-profile`
and meet the [local owner and binding requirements](../../.agents/docs/CLI.md#start-a-local-agent-by-ref).
The ref selects one existing branch. There is no creation or transfer.
Without a ref, the default profile remains `work`. Work selects discovery, Agent get/send, Jobs list/get/read/send/cancel/ack, Events and receipt lookup, subject to host capabilities.
Select `--mcp-profile harness` to add the available harness tools, or `--mcp-profile authoring` for every supported Control method. Stdout carries MCP messages and diagnostics use stderr. Existing
MCP-client inspection commands remain separate.

To enable finite output reads in standalone Work, select the original local tools for the Agent. For example, the following command admits a Graph of file reads under `./repo` and lets the caller read its node results.

```sh
aw mcp serve --stdio --mcp-profile work --tools-mode read-only --tools-root ./repo --tools-allow read,batch
```

Local tools default to `off`. Selecting a native Job constructor such as `batch` also grants its companion Jobs controls, including `jobs_read`. MCP advertises `aw_jobs_read` when the profile exports it and the bound Agent has that reader. Each call checks publication and the original producer’s authority.

`inspect` exports only the following reads, and only when the bound Control
supports them:

- `system.describe`, `agents.get`, `agents.list`, `agents.access.list`, `sandboxes.list`
- `inputs.list`, `inputs.read`, `jobs.list`, `jobs.get`, `jobs.read`, `operations.get`, `events.read`
- `harnesses.list`, `harnesses.get`, `harnesses.diff`

`tools/list` is the tool catalog for this connection. `aw_system_describe` intentionally
returns the original Control description, **not** the filtered MCP catalog; a
method named there may be unavailable over MCP. Calling an unlisted tool, even
by its correct name, is refused before its AW arguments are decoded. Current
Store permissions still apply to every listed read.

### Inspect the bound origin as a resource

On an `inspect` connection that advertises origin resources, `resources/list` gives their fixed addresses. Use `resources/read` on an advertised URI.

| URI | JSON text returned under current authority |
|---|---|
| `aw://origin/agent` | The same `AgentView` as `agents.get` on the bound origin. |
| `aw://origin/job` | The bound Agent’s `jobs.get` snapshot, including its visible harness selection. |

For example, `resources/read` with `{"uri":"aw://origin/agent"}` returns one
`application/json` text entry. Parse `contents[0].text` as JSON. No arguments
select a caller or another Agent. Each read goes back to the owner. A URI
from an earlier listing is not a grant; after loss of View the read returns
an error with no contents. MCP 2026 responses use `ttlMs: 0` and
`cacheScope: "private"`; older clients must issue a new read for current state.
There are no URI templates, subscriptions or resource writes. The `work`, `harness` and `authoring` profiles expose tools.

Standalone Inspect opens the exclusive SQLite owner, not a write-free
database connection. With `--agent-ref` it validates the saved binding but
doesn't register a live Actor, bind a provider account or build an Agent.
Private `--session-id` and `--session-resume` retain their original startup
behavior, including possible reconciliation of legacy Event inputs during
registration. With no selector it creates a Session. Standalone Inspect
rejects local tool grants. It exposes Agent, Turn and durable source status through `aw_jobs_get`.
Its catalog omits `aw_jobs_list` and `aw_jobs_read` because it has no live finite
Job manager. An embedded `inspect` connection to a live Control can list finite
Jobs, inspect their status and read retained output under the bound Agent's grants.
Inspect installs no root Queue driver, wake or harness activator;
it does not claim or execute pending root work.

With `work`, `harness`, `authoring` or `tasks`, `aw mcp serve` moves its already-built, journaled root Agent into a bound Queue driver.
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

### Submission Tasks (local stdio, MCP 2026-07-28 only)

[Runnable external Rust client: submit, poll and recover a lost reply](../../examples/sdk-mcp-tasks/README.md).

`--mcp-profile tasks` exports four tools: `aw_agents_send`, `aw_operations_get`,
`aw_jobs_get` and `aw_jobs_cancel`. Standalone `aw mcp serve` starts the original
Queue driver. On Linux, `aw mcp attach` uses the configured foreground Agent
on the running owner. Use this profile to submit and control real work. It requires a
persistent Store; it does not expose harness authoring or inspect resources.

Use `server/discover` and declare `extensions: {"io.modelcontextprotocol/tasks": {}}`
in the **current request's** client capabilities. A negotiated `aw_agents_send`
submits once under the supplied `operation_key`, then reads its original durable
receipt before returning `resultType: "task"`. Without the extension, the same
tool returns the ordinary submission receipt. The 2025 initialize protocol is
not supported by this profile; it remains supported by authoring and inspect.

- Poll `tasks/get` using the returned opaque `taskId`. Reconnect to the **same
  Store, caller and origin**. Every read rechecks access; the ID is not a grant.
  After a lost reply use `aw_operations_get` with the original key. An exact
  replay can recover the same handle; do not choose a new key to recover work.
- Pending, claimed and accepted Queue entries are `working`. Settled or
  inspected entries are `completed` with the original tool's **submission
  receipt**, not a Turn answer. Inspected is not proof of success or zero usage.
  A deleted pending entry is `cancelled`. Use `aw_jobs_get` on the exact Turn for
  execution status, answer, attachment and uncertainty.
- `tasks/cancel` is cooperative. With an allocated, unsettled Turn it requests
  cancellation through the original `jobs.cancel` owner. The Store checks the
  submission's custody proof and the Actor verifies its active Input and exact Turn,
  using the same cancellation key on retries (the 64 hex digits after `ho_` in the Queue
  request ID). No Turn yet, or already terminal: acknowledgement only. No
  deferred cancellation. Neither acknowledgement nor disconnect proves termination.
- No in-task input requests. `tasks/update` acknowledges a known accessible
  task but ignores unmatched responses; it cannot send Input. No task list,
  notifications, saved results or background polling. Times come from Queue
  audit facts. No separate Task expiry (`ttlMs: null`); original custody and
  current permissions are still required.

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
`Send + Unpin + 'static`. `ControlServer::new` and `serve_stdio` default to
`work`. For explicit inspection use `ControlServer::with_profile(control,
ExportProfile::Inspect)` or `serve_stdio_with_profile(control, ExportProfile::Inspect)`
from `aw_mcp::server`.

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
The authoring profile exposes `aw_alarm` when the bound owner advertises it.
Its returned Job ref is accepted by `aw_jobs_get` and `aw_jobs_cancel`.

| MCP tool | AW method | Write identity |
|---|---|---|
| `aw_system_describe` | `system.describe` | Read |
| `aw_agents_get` | `agents.get` | Read |
| `aw_agents_list` | `agents.list` | Read |
| `aw_sandboxes_list` | `sandboxes.list` | Read logical metadata; requires the bound list capability |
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
| `aw_alarm` | `alarm` | Register a one-shot deadline with an operation key, issuing Turn and `at` in UTC Unix milliseconds (decimal string). Requires a clock driver. |
| `aw_fs_watch` | `fs.watch` | Register a scoped file condition with `until`, or a directory change stream with `on` and optional `recursive`. The stream receipt supplies the Event subject and starting checkpoint. |
| `aw_events_read` | `events.read` | Read retained facts from a caller-owned checkpoint, including authorized file changes |
| `aw_events_subscribe` | `events.subscribe` | Keyed future delivery to an authorized recipient Agent |
| `aw_events_publish` | `events.publish` | Keyed custom marker publication from an authorized Agent |
| `aw_harnesses_prepare` | `harnesses.prepare` | Required operation key |
| `aw_harnesses_list` | `harnesses.list` | Read a page of private candidate metadata |
| `aw_harnesses_get` | `harnesses.get` | Read immutable candidate |
| `aw_harnesses_diff` | `harnesses.diff` | Read semantic difference |
| `aw_harnesses_activate` | `harnesses.activate` | Operation key and expected binding; requires a bound activator |
| `aw_jobs_list` | `jobs.list` | Read direct published finite Jobs of an exact Turn or, on a history-selected attachment, the bound Agent’s Turn refs with `scope: "turns"`. Supply `ref`, `limit` (1–64) and an optional `cursor`. |
| `aw_jobs_get` | `jobs.get` | Read |
| `aw_jobs_read` | `jobs.read` | Read a page of `stdout`, `stderr` or `result` for a Process or Graph node. UTF-8 is the default. Use the advertised base64 encoding for arbitrary bytes. Supply `ref`, `view`, a decimal byte `offset` and a byte `limit` (1–16384). |
| `aw_jobs_send` | `jobs.send` | Keyed UTF-8 text or EOF for an interactive Process or Graph node. |
| `aw_jobs_ack` | `jobs.ack` | Required operation key and exact node. Choose a delivered byte prefix or explicitly finish the consumer’s enrolled terminal streams. |
| `aw_jobs_cancel` | `jobs.cancel` | Required operation key. Eligible Work, Harness and Authoring connections accept listed finite Process or Graph roots. Attached Work can also offer a selected Turn, watch or alarm. |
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

## Follow durable Events

Use `aw_events_read` with an absolute subject selector and `after: "now"` for future markers or `after: "earliest"` for retained history. Each start returns an immediate empty page with a concrete `next` checkpoint. Save it before requesting a page. Pass it directly as `after` and optionally supply a bounded `wait_ms`. Persist each returned `next` with the page’s local effects. A lost response can be retried from the saved checkpoint under current authority. Stale or expired checkpoints require an explicit new baseline and reconciliation.

`aw_events_subscribe` takes `recipient_ref`, an absolute subject selector, `enabled`, and a stable `operation_key`. Optional `once: true` releases the subscription when the recipient durably accepts its first matching EventInput. Replaying the same key returns the original receipt. A fresh key can rearm the subscription for future events. `aw_events_publish` takes an exact custom Agent subject such as `d:local.i:alice.p:repo.a:root.e:#ready` and its own `operation_key`. This host profile publishes payload-free markers. Recover either mutation with `aw_operations_get` on the original key.

## Compose durable harness candidates

`aw_harnesses_prepare` accepts a stable `operation_key` and either a complete bounded `definition` or an exact base revision and typed edits, for example `{"operation_key":"review-v2","from":"<revision>","changes":{"append_instruction":"Cite the source."}}`. Edits can also change the name or limits, or repin a declared component revision.
It returns the original `request_id`, opaque `revision`, canonical `digest`
and `scope_agent_ref`. The definition uses exact component references, ordered
instructions, typed settings and existing Budget limits. Schema and semantic
validation are shared with native Rust. Publication stores metadata; it does
not resolve code or activate an Agent.

`aw_harnesses_list` with `{"limit": 16}` lists the caller's private candidates
for the bound Agent, including inactive revisions. Standalone Control can select
another authorized `scope_agent_ref` in the same Project. Each entry contains only `revision` and
`digest`. To continue, pass `next_after` as `after` with the same scope; null
means no more candidates. The page limit is 1–128.

`aw_harnesses_get` reads an immutable revision. `aw_harnesses_prepare` with `from` and `changes` derives a new revision. `aw_harnesses_diff` compares exact revisions and returns changed fields, setting keys and components.

Candidates are private to their stable owner in the verified Project. Current
Project membership and access to both the bound Agent and original Agent are
checked on every request. Fresh prepare additionally requires contribution
authority. Private definitions use existing encrypted vault custody. Same-key
prepare replay and `aw_operations_get` recover the original compact receipt
without running code or requiring payload decryption.

Definitions are bounded at 128 KiB. The same MCP result budget includes response
overhead, so a near-ceiling get may return LimitExceeded; use the original
control/attached SDK path for complete inspection. Results are never truncated.
Reopening restores durable metadata without starting execution. If a host has
explicitly adopted a candidate, its exact native preparation must be restored
before further Turns.

`aw_jobs_get` returns the Agent’s selected revision or the Turn’s admission-time revision. The selection reports `unavailable` when the caller lacks candidate visibility.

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
`aw_jobs_get` with the previous version to inspect progress.

Close is a CAS write with no operation key. After a lost reply, inspect state
and choose an observed revision for any explicit further close. An entered
close runs in an owned async task under ordinary dispatch capacity; cancellation
or disconnect drops its response waiter, not the close task. Normal server
shutdown waits for that task. Direct Control embeddings must likewise retain
an entered close future through settlement.

## Read and watch current state

`aw_jobs_get` accepts a canonical `ref`. Omit `after` for the current snapshot and its opaque `version`. Send that version as `after` to compare. Add `wait_ms` (up to 30000) to wait for a change. The response has `status` of `snapshot`, `unchanged` or `stale`. A stale version calls for a fresh baseline. The owner rechecks authority before returning a snapshot. For a listed Process or Graph, `value.kind` is `finite` and `value.job` carries its ref, kind, state, settlement and finished/total node counts. Intermediate changes may coalesce.

For a Process, pass the published Job ref directly to `aw_jobs_read`. For a Graph, append `/n:<coordinate>` to its Job ref, with coordinates from one through `total`. Select `result` for any node or `stdout` and `stderr` for a shell node. A page returns `text` and a `next_offset` when more retained bytes follow. At the retained end, use `writer_finished` to see whether the stream can grow and `truncated` to see whether bytes were lost. The default text profile returns an error if its range contains invalid UTF-8 or splits a character. Reading a page leaves it available for replay while retained.

If the tool’s input schema includes `encoding`, add `"encoding":"base64"` to read arbitrary bytes at any retained offset. The response has a `base64` field containing standard padded base64. For example, `"/wA="` represents two bytes. `limit`, `next_offset`, retention and ACK all count raw bytes.

On Work, Harness or Authoring connections that export `aw_jobs_ack`, add `"for_ack":true` to `aw_jobs_read` to enroll and credit the authenticated consumer. Use an exact node ref, including `/n:1` for a Process. Start at offset zero and advance by the UTF-8 byte length for text or the decoded byte length for base64. Repeating a delivered range is safe while retained. Inspect connections offer ordinary reads only.

After processing eight bytes of stdout, for example, call `aw_jobs_ack` with `{"ref":"<node ref>","boundary":{"mode":"through","stream":"stdout","through":"8"},"operation_key":"processed-8"}`. To discard unread bytes across this consumer’s enrolled terminal streams, use `{"mode":"finish"}` and another key. `aw_operations_get` recovers the original ACK after disconnect or Job retirement. The `released` flag stays false while another owner retains output or if native cleanup fails after the acknowledgement advances.

To enable live stdin for a local shell Agent on Unix, run `aw mcp serve --stdio --mcp-profile work --tools-mode full --tools-allow bash --tools-process-input`. Start the shell with `background: true` and `interactive: true`. For a Graph, put `background: true` on the Graph and `interactive: true` on its shell node. Work, Harness and Authoring export `aw_jobs_send` when the bound host advertises it. The flag grants `process.input` to the current Agent independently of its shell and Jobs tool selection.

Pass `{"mode":"process","ref":"<listed Process ref>","input":{"kind":"text","text":"hello\n"},"operation_key":"write-1"}` to `aw_jobs_send`. For an interactive Graph node use its exact node ref. Close stdin with `{"kind":"eof"}` and a fresh key. After a disconnect, look up the write with `aw_operations_get`. A confirmed write can be recovered after the Job retires. An unresolved write can have a partial effect.

To request cancellation of a listed Process or Graph, use `aw_jobs_cancel` with the canonical root and a saved `operation_key`. The connection's input schema includes finite roots when its host has a persistent Store and its bound Agent can issue native cancellations. Each fresh write rechecks control authority. Recover a lost reply with `aw_operations_get` on the original Store, principal and Agent. An `applied` receipt records the stop request. Observe the Job's `settled` field with `aw_jobs_get`.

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
**2025-11-25** (Tasks profile: 2026 only). Authoring advertises tools only; inspect also advertises resources when a bound-origin read is available.

| Boundary | Limit |
|---|---|
| Incoming MCP frame | 200 KiB |
| Original AW control request | 192 KiB |
| Serialized complete tool or resource read result | 128 KiB |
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

EOF detaches observation watches and drains entered Control calls, including close. The authoring CLI then stops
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
