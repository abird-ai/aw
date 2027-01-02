# Independent local owner client

The default binary depends on `aw-client` and uses the local owner transport. With no argument it opens no connection. An explicit private same-UID socket returns handshake and bounded snapshot metadata:

```sh
cargo run --locked -p aw-owner-client-example -- /absolute/private/owner.sock
```

This accesses the existing owner's configured accounts and history. It is not a user-device inference bridge, a credential transfer, or a multi-user login.

Run the native debug examples from the workspace root. Resolve Cargo's target
once in the same shell and checkout as the builds, after setting any
worktree-specific `CARGO_TARGET_DIR`:

```sh
target_dir=$(cargo metadata --locked --no-deps --format-version 1 |
  python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')
```

## Check foreground delivery after disconnect

From the workspace root, use a Full build and the loopback fixtures:

```sh
python3 examples/sdk-client/test_web_followup.py --aw "$target_dir/debug/aw"
python3 examples/sdk-client/test_web_followup.py --aw "$target_dir/debug/aw" --native --restart
python3 examples/sdk-client/test_web_steer.py --aw "$target_dir/debug/aw"
```

Two keyed follow-ups keep their order. Reopening doesn't dispatch either:
resume the original head explicitly, recover a lost reply, then resume the
second. The steer fixture checks a same-Turn update instead. Compare
[terminal controls](../../.agents/docs/CLI.md#inspect-and-queue-work-on-the-current-agent).
These tests use synthetic credentials and a local model fixture.

## Create and recover a private child

Start a persistent Linux owner with its usual Session and provider configuration and `--server-control --server-control-writes agents.create`. Save the parent's canonical origin and the creation key before sending. The Rust commands below print the durable creation receipt.

```sh
cargo build --locked -p aw-owner-client-example --example observe_turn
observe="$target_dir/debug/examples/observe_turn"
origin=$(aw attach --server-socket "$SOCKET" --attach-control-origin)
"$observe" "$SOCKET" "$origin" --create-agent "$CREATE_KEY" 'Private reviewer'
"$observe" "$SOCKET" "$origin" --recover-create "$CREATE_KEY"
```

For MCP, select creation on the Work connection too. Call `aw_agents_create` with `operation_key` and an optional `title`. The owner publishes a private child in the parent's Project with the owner's default Sandbox. It starts the child worker with an empty queue. No initial Turn or model call runs.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work --mcp-writes agents.create "$origin"
```

After a lost reply, reconnect to the saved parent and call `aw_operations_get` with the saved key, or use the Rust recovery command above. An `applied` receipt names the original child. The lookup also works with writes disabled after reopening the same parent Session. A Session change retires the old attachment and child worker. Child execution and Turn observation require their own authority.

## Recover a child's initial Turn

To create a private child with one initial Input, start its parent owner with `--server-control --server-control-writes agents.create --server-control-create-task`. Save the parent origin and a fresh creation key before submission. For Rust, pass the initial task after the title. On MCP Work, enable the task field and call `aw_agents_create` with `operation_key`, `title` and `task`.

```sh
"$observe" "$SOCKET" "$origin" --create-agent "$CREATE_KEY" 'Private reviewer' 'Review the change.'
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work --mcp-writes agents.create --mcp-create-task "$origin"
```

The worker runs the initial Input under the child's configured harness. After a lost reply, poll `aw_operations_get` or run `--recover-create` with the original creation key. Enable `--server-control-child-turns` on the parent owner to read the running Turn once its journal links it to the accepted Input. A queued Input can still be recovered by key while it waits for admission. After settlement, a read-only reopen of the same parent Session can serve the Turn.

```sh
"$observe" "$SOCKET" "$origin" --resume-child "$CREATE_KEY"
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-child-turn "$CREATE_KEY" "$origin"
```

While the child runs, the Rust command returns the original submission, the running Turn and its admitted harness. On MCP Inspect, call `aw_jobs_get` with the selected Turn ref. To wait for a change, pass the snapshot’s `version` as `after` with a bounded `wait_ms`. The same connection can read the completed Turn and its visible answer. Cancellation and delegation require separate authority.

## Send a follow-up to the same child

Keep the parent origin and the key that published the private child. On its running owner, select `--server-control --server-control-writes agents.send --server-control-child-send`. If the same owner also creates the child, include `agents.create` in the write list. Save a fresh send key before submitting the follow-up.

```sh
"$observe" "$SOCKET" "$origin" --send-child "$CREATE_KEY" "$SEND_KEY" 'Which case should I test first?'
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work --mcp-writes agents.send \
  --mcp-child "$CREATE_KEY" "$origin"
```

On MCP Work, call `aw_agents_send` with the selected child’s `agent_ref`, the follow-up text and the send key. The live child’s Actor accepts the Input. After a lost reply, use `aw_operations_get` with the send key on the original parent. Repeating the send with the same key and text returns its receipt, including after a same-Session reopen. A fresh send requires the child’s live worker.

To follow the original send from admission through settlement, enable `--server-control-child-turns` on the parent and supply both saved keys. A fresh attachment after a read-only reopen can recover the settled Turn.

```sh
"$observe" "$SOCKET" "$origin" --resume-child "$CREATE_KEY" "$SEND_KEY"
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-child "$CREATE_KEY" \
  --mcp-child-send-turn "$SEND_KEY" "$origin"
```

On MCP Inspect, call `aw_jobs_get` for the Turn ref selected by the send receipt. To recover a task supplied at creation, use the one-key command above. The [runnable reviewer](test_owner_harness.py) checks both answers, their admitted harness and the prior conversation seen by the second Turn.

## Page a private child’s Turn history

Start the Linux owner with `--server-control --server-control-child-history`. Save the original parent Agent ref and the private child’s creation key. While the child is registered on that owner, list its Turns newest first.

```sh
"$observe" "$SOCKET" "$origin" --child-history "$CREATE_KEY" 1
"$observe" "$SOCKET" "$origin" --child-history "$CREATE_KEY" 8 "$NEXT_CURSOR" --max-pages 3
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile inspect \
  --mcp-child-history "$CREATE_KEY" "$origin"
```

Call `aw_jobs_list` with `scope: "turns"`, the exact child `ref` in its schema and a `limit` from 1 to 64. Save the returned `next_cursor` and pass it as `cursor` on either transport. A null continuation marks the final page. Reconnecting to the same child registration preserves the first page’s membership, even if more Turns have since run. A new first page includes those later Turns.

The Rust example accepts the same [page budget and checkpoint](#page-the-bound-agents-turn-history) for a child as for the bound Agent. The list returns canonical Turn refs. Use the separately authorized child Turn reader to observe an execution. Listing starts no child worker. If the owner has restarted, an authorized caller can replay the original creation to reactivate that child, then start a fresh listing. [Runnable Rust and MCP workflow](test_owner_resume_run.py)

## Cancel one private child Turn

Start the parent owner with `--server-control --server-control-writes jobs.cancel --server-control-child-cancel`. Save a fresh cancellation key and the keys of the Input to stop. The initial Input needs its creation key. A follow-up needs the same creation key and its own send key.

```sh
"$observe" "$SOCKET" "$origin" --cancel-child "$CREATE_KEY" "$CANCEL_KEY"
"$observe" "$SOCKET" "$origin" --cancel-child "$CREATE_KEY" "$SEND_KEY" "$CANCEL_KEY"

aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work --mcp-writes jobs.cancel \
  --mcp-child-cancel --mcp-child-turn "$CREATE_KEY" "$origin"
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work --mcp-writes jobs.cancel \
  --mcp-child-cancel --mcp-child "$CREATE_KEY" --mcp-child-send-turn "$SEND_KEY" "$origin"
```

On MCP Work, call `aw_jobs_cancel` with the exact Turn `ref` advertised in the tool schema and the saved `operation_key`. An applied receipt identifies the original Turn. After a lost reply, use `--operation "$CANCEL_KEY"` or `aw_operations_get` on the original parent. A same-key replay for that Turn returns the original receipt even while a later Turn is running or after the same Session reopens with the child worker stopped. Receipt lookup on that Session also works with writes disabled. Use the independently authorized child Turn observation commands above to see the Turn settle as cancelled.

## Select a prepared harness for a private child

On the running parent, enable `--server-control --server-control-writes harnesses.prepare,agents.create --server-control-create-harness`. Enable `--server-control-harness-reads` to review candidate definitions and `--server-control-create-task` to run a task at creation. Open the Harness connection below and call `aw_harnesses_prepare` with an operation key and a native-compatible `definition`. Save its `revision` and `digest`. After a lost reply, `--recover-prepare` and MCP `aw_operations_get` return the original publication receipt.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile harness --mcp-writes harnesses.prepare "$origin"
"$observe" "$SOCKET" "$origin" --recover-prepare "$PREPARE_KEY"
```

Derive a second candidate with `aw_harnesses_prepare` using its own key, the original revision as `from`, and `changes`. On an attached Harness connection with `--mcp-writes none`, call `aw_harnesses_get` for each exact revision and `aw_harnesses_diff` with `before` and `after`. The Rust example recovers each preparation by key, checks the definition against its receipt, and compares the two revisions. These reads work after a same-Session restart with writes disabled.

```sh
"$observe" "$SOCKET" "$origin" --get-candidate "$PREPARE_KEY"
"$observe" "$SOCKET" "$origin" --get-candidate "$DERIVED_KEY"
"$observe" "$SOCKET" "$origin" --diff-candidates "$BASE_REVISION" "$DERIVED_REVISION"
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile harness --mcp-writes none "$origin"
```

If the client loses the revision references, enable `--server-control-harness-list` on the parent owner. Call `aw_harnesses_list` on a read-only Harness connection with `limit` (1–128). Each row contains a revision and its digest. Match a saved digest to recover the exact revision for inspection or selection. To continue, pass the returned `next_after` as `after` on the same origin, including after a same-Session restart. A null continuation ends the page walk. Each request reads the current inventory in digest order.

```sh
"$observe" "$SOCKET" "$origin" --list-candidates 1
"$observe" "$SOCKET" "$origin" --list-candidates 1 "$NEXT_AFTER"
```

The runnable example supplies a derived revision as `harness_revision` on MCP Work. It requests the application’s review instructions, the native `read` tool and two tools from an external MCP server. The owner grants one of those external tools to this child. After losing the create reply, the application recovers the same child with `aw_operations_get` at the parent. The Rust observer checks the creation receipt and the admitted revision. Between Turns the application switches that child back to a base revision with no tools. The follow-up retains the first answer in its conversation history.

```sh
"$observe" "$SOCKET" "$origin" --create-agent "$CREATE_KEY" 'Private reviewer' --harness "$DERIVED_REVISION" 'Review the change.'
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work --mcp-writes agents.create \
  --mcp-create-harness --mcp-create-task "$origin"
```

### Choose the child's tools

Set `tools` on the harness definition. The stock child can keep the same `aw.cli / created-agent / fixed-v1` Toolset for every policy.

| `tools` in the definition | Model-visible tools |
| --- | --- |
| Omitted | Inherit the selected Toolset under the host’s current grants. |
| `[]` | Expose no tools. The child can still answer with its provider. |
| `["read", "grep"]` | Expose the named tools that the selected Toolset, registry and current grants allow. If only `read` is available, the model sees only `read`. |

A list may contain up to 32 distinct tool names. Applications can name their own collections, such as “read-only”, and choose the members. For a filesystem read-only guarantee, give the child a read-only filesystem grant. The list controls which tools the model may call. A selected tool, including a shell or a batch tool, still runs with its own scope and permissions.

To derive a new candidate on an MCP Harness connection, pass the original revision as `from`.

```json
{
  "operation_key": "prepare-child-reads",
  "from": "<base-revision>",
  "changes": {"tools": ["read", "grep"]}
}
```

In a derived edit, omitting `changes.tools` preserves the base selection. Use `"tools": []` to clear all declarations or `"tools": null` to restore inheritance. In Rust, set the same field on a local copy of the definition.

```rust
draft.tools = Some(vec!["read".into(), "grep".into()]);
let candidate = client.harnesses().prepare(&prepare_key, draft).await?;
```

Use the resulting revision at creation or activate it between Turns. Previously saved definitions that used the `read-only-v1` and `none-v1` component pins retain their original restrictions and receipts. [Change the same child between Turns](#change-the-same-child-between-turns)

### Give one child an external MCP tool

Choose the child's creation key before starting the Linux owner. Configure the endpoint and grant the remote tool using the existing MCP client flags. This example uses a stdio server that advertises `lookup`.

```sh
CREATE_KEY="notes-child"
aw agent --server-socket "$SOCKET" --server-control \
  --server-control-writes harnesses.prepare,agents.create \
  --server-control-create-harness --server-control-create-task \
  --server-control-child-mcp "$CREATE_KEY" \
  --mcp-stdio "notes=$NOTES_SERVER" --mcp-allow notes:lookup
```

Use the usual provider and Session options for the owner. `NOTES_SERVER` is the absolute executable path on that host. The owner connects and discovers tools at startup. The creation key scopes its grants to one private child at this parent. The application selects tool names on an ordinary harness revision, through either Rust or MCP.

```json
{
  "operation_key": "prepare-notes-tools",
  "from": "<base-revision>",
  "changes": {"tools": ["mcp__notes__lookup"]}
}
```

Create the child with `operation_key: "notes-child"` and the returned `harness_revision`. For an initial Input, include `task`. The child keeps its own registry and invokes the external tool under its own actor and original Turn journal. An empty tool list hides all declarations. An omitted list inherits the tools the owner grants to this child. A sibling can use the same revision and has only its own grants.

Session replacement or owner shutdown retires the child workers and the external connection. After reopening the Session, Rust and MCP can recover the original receipts and revision. To use the external tool again, start the owner with the endpoint and grant for the same creation key. A saved tool name by itself grants no access.

### Select a registered Skill for one child

Register an instruction file on the owner machine. In this example, the application supplies the name and writes the file.

```sh
aw skill add citations ./skills/citations.md --config-file "$CONFIG"
```

Start the parent with that same `--config-file "$CONFIG"`, `--server-control`, `--server-control-writes harnesses.prepare,agents.create`, `--server-control-create-harness` and `--server-control-skill citations`. Repeat the Skill flag to offer additional registered names. On an MCP Harness connection with the `harnesses.prepare` write, derive a candidate from a revision the caller can read.

```json
{
  "operation_key": "child-with-citations",
  "from": "<base-revision>",
  "changes": {"append_skill": "citations"}
}
```

Rust submits the same edit through its typed client.

```rust
let edit = aw_client::DeriveHarnessRequest {
    from: base.revision().clone(),
    changes: aw_client::HarnessChanges {
        append_skill: Some("citations".into()),
        ..Default::default()
    },
};
let candidate = client.harnesses().prepare(&key, edit).await?;
```

Use the returned revision as the child's `harness_revision`. The owner reads the offered files at startup. Preparation copies the selected text into one instruction block, after any `append_instruction` in the same edit. The resulting definition can hold up to 16 instruction blocks and 64 KiB of instruction text in total. A child on the base keeps its original instructions. Tool selection and filesystem permissions are independent.

Save the selected name with the key and parent origin if the application needs to record its source choice. The revision digest covers the complete definition, including the Skill text. Once published, the revision retains its text across file changes and owner restarts. An exact retry or `operations.get` recovers the same receipt even after the name is withdrawn. To pick up an edited file, restart the owner with that name offered and prepare from the original base with a fresh key. A fresh request for an unoffered name fails before publication.

### Observe a private child Agent

Start the parent with `--server-control --server-control-child-agents`. Recover the published child ref with its saved creation key, then read the child on Rust or MCP Inspect. A taskless child can be inspected immediately. The same read works after reopening the parent Session with `--server-control-writes none`.

```sh
"$observe" "$SOCKET" "$origin" --observe-child "$CREATE_KEY"
"$observe" "$SOCKET" "$origin" --observe-child "$CREATE_KEY" "$VERSION" 1000
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile inspect --mcp-child "$CREATE_KEY" "$origin"
```

Call MCP `aw_jobs_get` with the child’s exact `ref`. The Agent snapshot includes `selected_harness` and the activity visible to this caller. Use `selected_harness.binding.binding_revision` when preparing an activation. Use the snapshot’s opaque `version` for conditional reads. A response of `unchanged` echoes that version. After `stale`, read a fresh snapshot. The child's Turn reader provides the admitted revision and answer for a particular Input.

### Change the same child between Turns

Include `harnesses.activate` in the parent owner's `--server-control-writes`. Obtain `EXPECTED_BINDING` from the child Agent’s current `selected_harness` or from a saved activation receipt. Save the parent origin and a fresh activation key. Use the original creation key to select the child.

```sh
"$observe" "$SOCKET" "$origin" --activate-child "$CREATE_KEY" "$ACTIVATION_KEY" "$EXPECTED_BINDING" "$BASE_REVISION"
"$observe" "$SOCKET" "$origin" --operation "$ACTIVATION_KEY"
```

For MCP, attach with `--mcp-profile harness --mcp-writes harnesses.activate --mcp-child "$CREATE_KEY"`. Call `aw_harnesses_activate` with the selected `agent_ref`, candidate `revision`, decimal-string `expected_binding`, `boundary: "next_turn"`, and the new `operation_key`. After a lost reply, `aw_operations_get` at the parent returns the committed child binding. A fresh activation needs the live, idle child worker and a revision within its original execution limits. A same-key replay returns the historical receipt even after later switches. After owner restart, explicit replay of the original creation can restore the child at its current binding.

Run the application’s reviewer against the stock owner and Rust observer. The fixture reads a workspace file, invokes a separately running MCP server and checks an undeclared write. It also exercises a sibling using the same revision and restores the original child after the owner withdraws the external grant.

```sh
cargo build --locked --offline -p aw-cli --bin aw -p aw-owner-client-example --example observe_turn
python3 -B examples/sdk-client/test_owner_harness.py --aw "$target_dir/debug/aw" --observer "$target_dir/debug/examples/observe_turn"
```

## Recover siblings sharing a Tool root

On the running owner, create each child with its own saved creation key and initial task. Private children of this parent inherit the same Tool root. While one child runs, the other child can be published with `initial_input.state` set to `pending` and no `turn_id`. Read its original key with `--recover-create` or MCP `aw_operations_get`. The workers claim their Inputs as the root becomes available.

On graceful shutdown, the admitted Turn can finish and a waiting Input stays in the Store. After reopening the same parent, a receipt lookup with writes disabled leaves that Input pending. To resume it, use an owner with `agents.create` and `--server-control-create-task`, then repeat the original create command with the same key, title and task. The worker runs the existing Input. After settlement, `--resume-child` and `--mcp-child-turn` use each child's own creation key to read its result.

```sh
cargo build --locked --offline -p aw-cli --bin aw -p aw-owner-client-example --example observe_turn
python3 -B examples/sdk-client/test_owner_siblings.py --aw "$target_dir/debug/aw" --observer "$target_dir/debug/examples/observe_turn"
```

The writer edits a workspace file. Once its Turn settles, the application reads its answer and saves it as the editor's initial task in SQLite, together with the source Turn, parent origin, creation key and selected harness revision. The reviewer is using the shared root when the editor is published. The application loses the editor's creation reply, and the owner shuts down with its initial Input still pending.

A read-only reopen recovers the editor and pending Input by creation key. On a write-enabled reopen, the application submits the saved creation with the same title, task, key and harness revision. This requires `--server-control-create-task` and `--server-control-create-harness` alongside the `agents.create` write. The editor runs that original Input. A final read-only reopen recovers all three Turns in Rust and MCP.

## Recover a handoff between two children

The application gives two private children their instructions. After the first Input settles, the coordinator reads the complete answer from its exact Turn. It reads the reviewer’s Agent revision and selected harness binding in one `--observe-child` snapshot. In its own SQLite database it commits the source Input, Turn and admitted harness together with the reviewer’s creation key, exact binding and full `agents.send` request. The request carries the observed Agent revision as `expected_revision`. The coordinator exits before sending. A new process reconnects to the same running Linux owner and submits the saved target, text and operation key.

`--send` (or `--lose-reply`) conditionally clears the planner as foreground **before** submission. A concurrent sender loses that comparison. `--resume` never initiates a fresh send. It verifies the source and destination publications, original delivery, admitted binding and attached answer before switching the application's foreground to the reviewer. `--inspect` shows that choice; `null` after initiation means neither child may answer as foreground. Missing receipt after a crash requires inspection, not a second send. No live Session moves.

The application preserves ordinary nonblank answers verbatim. A direct send cannot carry CRLF, NUL or several other control characters. The coordinator forwards those answers as a JSON string on the line after `Handoff text (JSON string)`. A blank answer or a literal answer starting with that marker plus a newline uses the same representation. The sibling initial task can carry literal CRLF and C1 characters. Both workflows check the final UTF-8 bytes against the owner’s advertised Input limit before saving their decision. The exact saved prompt is reused on restart. The owner also enforces the complete Control request limit.

The example discards the send reply, recovers the accepted Input through `aw_operations_get` at the original parent, and reads the second Turn with the child’s creation key and the saved send key. Rust and MCP check the original children, Inputs, admitted revisions and Turns. The loopback provider handles one request per child. [Consumer source](test_owner_join.py)

```sh
cargo build --locked --offline -p aw-cli --bin aw -p aw-owner-client-example --example observe_turn
python3 -B examples/sdk-client/test_owner_join.py --aw "$target_dir/debug/aw" --observer "$target_dir/debug/examples/observe_turn"
```

To exercise a concurrent change, run the [binding workflow](test_owner_join_binding.py) with the same binaries.

```sh
python3 -B examples/sdk-client/test_owner_join_binding.py --aw "$target_dir/debug/aw" --observer "$target_dir/debug/examples/observe_turn"
```

One review Input is already queued when a second coordinator saves its decision. Another client switches the reviewer away and back to the same harness revision and digest. A fresh send from the second checkpoint gets a conflict. Its key has no receipt and the first Input is still the only one queued. When that Input runs, Rust and MCP can recover its answer. The first coordinator withholds the review because the Turn was admitted under the later binding generation.

Checkpoint creation needs `--server-control-child-agents` for the destination snapshot. An explicit drive of an accepted Input checks its current binding before waking it. For release, the coordinator compares the **settled Turn’s admitted binding** with the checkpoint, including its binding revision. A live harness change after admission does not invalidate an earlier matching Turn. For an older checkpoint without a saved destination binding, use `--inspect` for its receipt and the Rust observer’s `--resume-child CREATE_KEY SEND_KEY` to inspect the factual Turn. That checkpoint has no recorded binding against which to release a review.

Add `--restart-owner` to the Python command to exercise two graceful restarts of the same parent Session. The coordinator saves the destination's original taskless creation request and publication ID in its handoff. On the first reopen, it finds no receipt for the saved send key, verifies the original publication, then replays the exact creation key, title and harness revision before sending. This owner grants `agents.create` and `agents.send` with `--server-control-create-harness`, `--server-control-child-agents` and `--server-control-child-send`. After the Input settles, the fixture reopens the Session with writes disabled and `--server-control-child-turns`. The same coordinator recovers the send receipt and both clients read the original Turns. Each child receives one model call across both restarts.

Use `--restart-pending --drive-pending` to stop the owner after it accepts the destination Input and then run that original Input on the restored child. The coordinator reads its saved request and replays the taskless creation. On an MCP Work connection selected with `--mcp-child CREATE_KEY --mcp-resume-pending SEND_KEY`, it calls `aw_agents_send` with the saved key, child ref and complete original text. The resulting Turn is readable from Rust and MCP after a final read-only reopen. The three fixture calls are the source plan, the source follow-up that held the shared Tool root, and the recovered review. To use that recovery step against an existing checkpoint, run the coordinator with `--resume --drive-pending` from the directory containing its `handoff.sqlite` and `owner.sock`.

With `--restart-pending` alone, the application plans a separate reviewer task, “Name a verification step for this review.” It saves both requests and their distinct keys in the same SQLite transaction. A follow-up on the source child holds the shared Tool root while the reviewer Input is queued.

On a read-only reopen, the coordinator runs `--inspect` from the directory containing its `handoff.sqlite` and `owner.sock`. It reads the saved send key once through `operations.get`. Its JSON includes the parent origin, destination Agent, send key and current receipt. Before submission the receipt is `null`. After acceptance the pending receipt carries the original `request_id` and omits `turn_id`.

On the write-enabled reopen, the application replays the taskless creation and original send. The receipt still shows the same pending Input. The fresh verification request wakes the worker. It runs the original review first, then receives the verification prompt with the review in its history. On a final read-only reopen, Rust and MCP read both reviewer Turns by their individual send keys. The four loopback calls are the source plan, the source follow-up, the review, and the verification. When there is no further application work, the coordinator can report the pending receipt and stop.

## Select a harness for an owner-funded child

On a native foreground run, the owner can grant delegation with `--subagent-enabled` and expose the `harness` tool with `--tools-allow harness`. The parent model prepares a harness, then passes the returned `revision` as `harness_revision` to `agent` along with the child's first task. The child runs that task under the selected revision and the parent's delegation budget. The example runs twice with a loopback provider. The caller supplies review instructions in one Store and planning instructions in another. Both children use the same constructor, receive one child model attempt and have a positive tool-call limit. The owner sets `--subagent-tools off`. Even with `tools: ["read"]` in its definition, the child receives zero tool declarations.

```sh
cargo build --locked --offline -p aw-cli --bin aw -p aw-owner-client-example --example observe_turn
python3 -B examples/sdk-client/test_owner_delegation.py --aw "$target_dir/debug/aw" --observer "$target_dir/debug/examples/observe_turn"
```

After the foreground run exits, `aw session show` recovers the parent's tool results and `aw subagent list --output-json` reports the child relation, payer, allocation and usage. The example reads the admitted revision and answer through standalone MCP Inspect on the original parent, then reopens the child's Session with Turn reads and checks the same result with the Rust observer.

## Submit to the running Agent

Start a persistent Linux owner with its configured provider and `--server-control --server-control-turns --server-control-writes agents.send`. Save the operation key and bound Agent ref before submitting.

```sh
cargo build --locked -p aw-owner-client-example --example observe_turn
origin=$(aw attach --server-socket "$SOCKET" --attach-control-origin)
"$target_dir/debug/examples/observe_turn" "$SOCKET" "$origin" --send "$SEND_KEY" 'Summarize this Session.'
"$target_dir/debug/examples/observe_turn" "$SOCKET" "$origin" --resume-run "$SEND_KEY"
```

The first command to the observer returns an Input receipt. The second looks up that key and reads the exact Turn once the queue reports settlement. A web prompt and a direct Input share the same foreground Agent. While an Input is running, the browser shows the Agent as working and the composer holds the draft. A fresh request refused with `conflict/not_started` can use its original key when the Agent is free.

For MCP, launch the attachment below and call `aw_agents_send` with `agent_ref`, `text` and a saved `operation_key`. A read-only attachment can recover the operation with `aw_operations_get`.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work --mcp-writes agents.send "$origin"
```

For submission Tasks, also enable `jobs.cancel` in the owner's `--server-control-writes` and start this attachment:

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile tasks --mcp-writes agents.send,jobs.cancel "$origin"
```

Negotiate MCP 2026-07-28 with the Tasks extension. Save the `taskId` from `aw_agents_send` and poll it with `tasks/get` after reconnecting to the same owner and Agent. After a lost send reply, look up the original key with `aw_operations_get`. Use `tasks/cancel` to request cancellation of an allocated, unsettled Turn. Poll the Task for the Input receipt, then read `aw_jobs_get` on the exact Turn for its execution outcome.

## Recover a direct send

Save the operation key before submitting `agents.send` on the original queue-driving connection. After reopening that SQLite Session with the same principal, the stock Linux owner can recover the Input and its Turn with writes disabled. Start the owner with `--server-control --server-control-turns --server-control-writes none`.

```sh
cargo build --locked -p aw-owner-client-example --example observe_turn
origin=$(aw attach --server-socket "$SOCKET" --attach-control-origin)
"$target_dir/debug/examples/observe_turn" "$SOCKET" "$origin" --resume-run "$SEND_KEY"
```

The example uses the bound Agent as both origin and target. It looks up the original key, then reads the exact Turn if the receipt is settled and Turn observation is available. On a receipt-only connection the returned submission still identifies the Input. Use the reported `admitted_harness` for the revision recorded on that Turn. For MCP Inspect, recover the same key with `aw_operations_get`, then open an attachment with `--mcp-turn TURN_REF` and call `aw_jobs_get`.

Run the recovery example from the repository root. It holds child provider calls open for observation and cancellation, recovers the original receipts and checks that replay leaves the next Turn running through completion.

```sh
cargo build --locked -p aw-cli --bin aw
python3 -B examples/sdk-client/test_owner_resume_run.py --aw "$target_dir/debug/aw" --observer "$target_dir/debug/examples/observe_turn"
```

## Page the bound Agent's Turn history

Start the Linux owner with `--server-control --server-control-turn-history`. The example accepts a page size from 1 to 64 and an optional cursor. To follow a Turn through `jobs.get`, enable `--server-control-turns` on the owner as well.

```sh
cargo build --locked -p aw-owner-client-example --example observe_turn
observe="$target_dir/debug/examples/observe_turn"
origin=$(aw attach --server-socket "$SOCKET" --attach-control-origin)
"$observe" "$SOCKET" "$origin" --turn-history 1
"$observe" "$SOCKET" "$origin" --turn-history 1 "$NEXT_CURSOR" --max-pages 3
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-turn-history "$origin"
```

Each Rust command prints one JSON page per line. The default is one page. `--max-pages N` reads up to N pages (0–255) and stops early at the end. Process each complete page and save its `next_cursor` together with your application changes. A non-null cursor resumes the listing from that page on a new connection. A null cursor marks completion. Rust and MCP can resume each other’s pages on the same live owner. In MCP, use `aw_jobs_list` with `scope: "turns"`, the exact Agent `ref`, `limit` and the optional `cursor`. A new Turn admitted between requests appears on a fresh first page. After owner restart, start fresh and use saved canonical refs to recognize Turns already processed.

## Discover the active Turn

Start the Linux owner with `--server-control --server-control-agent`. For a workflow that follows the discovered Turn through settlement, also enable `--server-control-turns`. Discover the bound Agent and read it directly.

```sh
cargo build --locked -p aw-owner-client-example --example observe_turn
observe="$target_dir/debug/examples/observe_turn"
origin=$(aw attach --server-socket "$SOCKET" --attach-control-origin)
"$observe" "$SOCKET" "$origin" --active-turn
```

The example prints a JSON Turn ref, or `null` when there is no readable active Turn. Save the returned ref to observe that execution even after another prompt starts. Omit `--active-turn` to read the full Agent snapshot and its `version`. To compare on reconnect, pass the saved version and an optional wait in milliseconds.

```sh
"$observe" "$SOCKET" "$origin" "$AGENT_VERSION" 15000
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-observe-agent "$origin"
```

On MCP, call `aw_jobs_get` with the bound Agent ref. A changed Agent snapshot can precede Turn admission. If `value.agent.active_turn` is absent, compare again using the returned `version` and your remaining wait budget. A Turn can also finish between reads; use [Turn history](#page-the-bound-agents-turn-history) to find missed executions. When visible, use the Agent ref and decimal `active_turn` to pin the Turn for a connection with `--mcp-turn`. The owner’s web request number has a separate identity.

## Observe an exact Turn on the running owner

Start the Linux owner with `--server-control --server-control-turns` and its usual Session options. An observer needs the private socket and a canonical Turn ref from that Agent. Save the ref and the opaque `version` returned by `jobs.get` to resume on a new connection.

```sh
cargo build --locked -p aw-owner-client-example --example observe_turn
observe="$target_dir/debug/examples/observe_turn"
"$observe" "$SOCKET" "$TURN_REF"
"$observe" "$SOCKET" "$TURN_REF" "$VERSION" 15000
```

With a version, the last argument bounds the wait in milliseconds (default zero). A changed snapshot carries `value.job.observation` and `value.admitted_harness`. The observation records execution status, history attachment and any visible result. A bound harness identifies the revision admitted for that Turn. `unbound` records the absence of a binding, and `unavailable` withholds provenance under the caller's current authority. A conditional read can also return `unchanged` or `stale`. Read again without `after` to establish a fresh baseline after `stale`.

An MCP Inspect connection selects the same Turn. Call `aw_jobs_get` with its exact `ref`, then with the saved `after` and optional `wait_ms`.

```sh
origin=$(aw attach --server-socket "$SOCKET" --attach-control-origin)
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-turn "$TURN_REF" "$origin"
```

### Cancel the exact foreground Turn

Include `jobs.cancel` in the owner's `--server-control-writes` along with `--server-control-turns`. Save the canonical Turn ref and a new cancellation key before submitting. Reconnect to the original owner under the same principal and origin to recover a lost reply.

```sh
"$observe" "$SOCKET" "$TURN_REF" --cancel "$CANCEL_KEY"
"$observe" "$SOCKET" "$TURN_REF" --receipt "$CANCEL_KEY"
"$observe" "$SOCKET" "$TURN_REF" "$VERSION" 15000
```

An `applied` receipt acknowledges delivery to the Turn’s execution owner. Read `value.job.observation.status` through `jobs.get` to learn the outcome. A retry with the same key and target recovers the original receipt, even after a successor starts. MCP Work selects both the exact Turn and the write. Call `aw_jobs_cancel` with `ref` and `operation_key`, then use `aw_operations_get` and `aw_jobs_get` for receipt recovery and settlement.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-turn "$TURN_REF" \
  --mcp-profile work --mcp-writes jobs.cancel "$origin"
```

The Linux workflow submits its first prompt by [canonical Agent locator](../../.agents/docs/LOCAL-PROTOCOL.md#submit-and-observe-an-exact-prompt), discards the reply, and recovers the same Turn after restarting on another Agent. It also observes and cancels running Turns, recovers a dropped cancellation reply and lets a later Turn finish after a delayed request for its predecessor. All inference uses a local fixture.

```sh
cargo build --locked -p aw-cli --bin aw
python3 -B examples/sdk-client/test_owner_turn.py --aw "$target_dir/debug/aw" --observer "$observe"
```

## Copy a finite output stream

The `copy_finite` example copies a finite node’s output into an application-owned SQLite database. It reads one 16 KiB page by default. Use `--pages N` to drain up to N pages on the same attachment. Pass a root returned by `jobs.list` to `jobs.get`. From the returned Process view, select `job.node(1)?`. For a Graph, select the node that produced the stream. Choose `stdout`, `stderr`, or `result` according to the node's available streams.

Start the Linux owner with `aw agent --server-control --server-socket "$SOCKET"` and its usual Session, provider and tool options. Use an absolute socket path inside a private, user-owned directory. For a shell Process, select the original Bash tool grant. In another terminal, discover the Agent once and save its ref with the node ref for reconnects.

```sh
cargo build --locked -p aw-owner-client-example --example copy_finite
copy="$target_dir/debug/examples/copy_finite"
origin=$(aw attach --server-socket "$SOCKET" --attach-control-origin)
"$copy" --pages 64 "$COPY_DB" "$HOST_CALLER" "$origin" "$NODE_REF" stdout --socket "$SOCKET"
```

The direct SDK connection reaches the running JobManager. Programs using stdio can use `-- aw attach --server-socket "$SOCKET" --attach-control-stdio "$origin"` in place of `--socket "$SOCKET"`. Both paths leave the owner running on disconnect. A trusted embedding can also supply its own bridge. A Session or branch switch that replaces the executing Agent retires the old Control binding.

`COPY_DB` is a dedicated file in your application’s private directory. Use a new file for a new stream, or the same copy database to resume. `HOST_CALLER` is your stable label for that trusted host and principal. Copying more output requires the original JobManager and its retained bytes. A restarted owner of the original Store can still recover a saved ACK.

Run the same command again to continue from the saved raw-byte offset. Each page commits its bytes, ending offset, and ACK key together before the consumer asks the owner to acknowledge that prefix. A bounded run stops early when it catches up to a live writer or finishes the stream. After a lost reply, it looks up the saved key through `operations.get`. If no receipt is visible, verify the original connection and authority. To submit just the saved ACK, use `--retry-ack` in place of `--pages N`, with the same database, scope and bridge. A failed or uncertain receipt keeps the checkpoint available for inspection.

When the writer has finished and all bytes are copied, export the raw stream to a new file. Export reads the local committed bytes in order and needs no owner connection. A final ACK can still need recovery independently of the completed copy.

```sh
"$copy" --export "$COPY_DB" > copied.bin
```

To exercise the stock Linux owner with its Rust, CLI and MCP clients, build the example as above and run the following with Bash and Python 3 on `PATH`. The first test starts a real `aw agent` with a local fixture provider. Separate MCP Work connections can send stdin, cancel a Job, or acknowledge output on that same owner. A Process and a Graph node consume UTF-8 input and EOF. The test recovers lost replies by their original keys, observes the Graph settle after cancellation, and finishes the 32,771-byte binary copy through the Rust client. The second test exercises lost ACK replies and cold Store recovery.

```sh
cargo build --locked -p aw-cli --bin aw
python3 examples/sdk-client/test_owner_copy.py --aw "$target_dir/debug/aw" --copy "$copy"
AW_COPY_FINITE_EXAMPLE="$copy" cargo test --locked -p aw-cli \
  --features client,mcp-server --test jobs_list copy_finite:: -- --ignored
```

## Drain a directory watch into SQLite

The `durable_changes` example can register a recursive directory watch on Linux and drain its changes into SQLite. It reads one page by default. With `--follow`, it keeps one attachment open, drains retained changes and waits for fresh Events. Ctrl-C ends observation. It uses the attached Rust SDK and a separate, application-owned SQLite database. Give it the original `fs.watch` operation key and a trusted Control v2 stdio bridge for the same host, caller, and Agent origin.

Start `aw agent` with `--server-control --server-control-register-watch --server-control-watch-events --server-socket "$SOCKET"` and the usual Session and provider options. Select `--tools-mode read-only --tools-allow read --tools-root "$SOURCE"` for the native file grant. In another terminal, select an existing Turn belonging to that Agent. Save its canonical ref and a stable registration key before creating the watch.

```sh
cargo build --locked -p aw-owner-client-example --example durable_changes
origin=$(aw attach --server-socket "$SOCKET" --attach-control-origin)
# Use the id of an existing Turn from aw attach --server-socket "$SOCKET" --attach-snapshot.
turn="$origin/t:$TURN_ID"
WATCH_KEY=histate:src
"$target_dir/debug/examples/durable_changes" --register "$SOCKET" "$turn" "$WATCH_KEY" .
"$target_dir/debug/examples/durable_changes" "$STATE_DB" "$HOST_CALLER" "$origin" "$WATCH_KEY" -- \
  aw attach --server-socket "$SOCKET" --attach-control-stdio "$origin"
```

`--register` prints the exact Job, condition and starting checkpoint. The drain command uses `operations.get` with the saved key, including if the registration reply was lost. It also accepts the key of a watch created by `aw_fs_watch` on MCP Work or by a model granted `fs_watch`. Run the drain command again with the same arguments to consume the next page. The owner continues recording changes while the client is disconnected. For a continuous reader add `--follow` before `"$STATE_DB"`. An MCP client can inspect the same watch by launching `aw mcp attach --stdio --server-socket "$SOCKET" --mcp-watch "$WATCH_KEY" "$origin"`. [MCP Inspect](../../crates/aw-mcp/README.md#replay-a-directory-watch-with-attached-inspect)

To run the Session as a foreground stdio owner instead, use its original state directory, working directory and tool configuration.

```sh
cargo run --locked -p aw-owner-client-example --example durable_changes -- \
  --follow "$STATE_DB" "$HOST_CALLER" "$ORIGIN_AGENT_REF" "$WATCH_KEY" -- \
  aw rpc --agent-stdio --session-id "$SESSION_ID" --state-dir "$AW_STATE" \
    --tools-mode read-only --tools-allow read,fs_watch --tools-root "$SOURCE" \
    --provider-profile "$PROFILE" --model-id "$MODEL"
```

Set `STATE_DB` in a private application directory outside the watched tree. Use the original owner's Session, tool root, working directory and provider configuration. The `aw rpc` command opens the local Session as its stdio owner and requires the Store to be available. Use `--follow` for a continuous index. Reopening the owner between pages interrupts filesystem coverage and can queue a full scan at each attachment. A host that already owns the Store can supply its trusted stdio bridge after `--`. `HOST_CALLER` is the application's stable name for the configured host and principal. The supplied command establishes that trusted attachment. Each invocation checks the origin, original watch scope, filter, and stream against the saved database. For a whole-tree index, register a recursive watch for create, modify, remove, and rename.

- The first transaction saves the registration checkpoint and queues `.` for an initial scan. A change queues the affected relative path. A rename queues both ends. A coverage gap queues `.` again.
- Each page updates the dirty paths and checkpoint in one transaction. A concurrent reader that loses the checkpoint comparison discards its page. Restart the command with the same database to continue.
- To reconcile an entry, read its `(path, at_checkpoint)`, inspect current files under the application's authorized root, then commit the index update and `DELETE FROM aw_dirty WHERE path = ? AND at_checkpoint = ?` together in that same database. A newer invalidation of the same path survives that delete. A full scan acknowledges only its own `.` entry. If the product index lives in another database, give its update a durable replay or outbox strategy.
- An expired checkpoint requires a full scan. Re-run with `--resync-expired` before `STATE_DB` to record a fresh checkpoint and the scan obligation atomically. Stale scope and unavailable authorization preserve the last committed checkpoint for investigation.

The example retains reconciliation work. The application owns file reads, deletion of stale index entries, and the graph or search index.

### Deliver future changes to the issuing Agent

Add `--server-control-writes events.subscribe` to the watch-enabled owner command. Save a new operation key for each change to delivery. The example resolves the subject from the original `WATCH_KEY` and selects its bound Agent as the recipient.

```sh
changes="$target_dir/debug/examples/durable_changes"
"$changes" --delivery "$SOCKET" "$origin" "$WATCH_KEY" enable "$ENABLE_KEY"
# Drain from the application's saved checkpoint, including changes recorded before enable.
"$changes" "$STATE_DB" "$HOST_CALLER" "$origin" "$WATCH_KEY" -- \
  aw attach --server-socket "$SOCKET" --attach-control-stdio "$origin"
"$changes" --delivery "$SOCKET" "$origin" "$WATCH_KEY" disable "$DISABLE_KEY"
```

A new generation starts at the current Event position. Repeating the original enable key recovers that generation’s update, including after withdrawal. Use `once` in place of `enable` to admit a single EventInput. The foreground owner records the occurrence for the recipient without starting a model Turn. Path details come from `events.read`. Disable withdraws future delivery and preserves retained changes and the application's checkpoint. If a reply is lost, use `operations.get` with its original enable or disable key to recover the update and generation.

### Observe and retire a directory watch

Save the `ref` printed by `--register` as `SOURCE_REF`. With watch replay enabled, query the source's current status. To allow cancellation, also start the owner with `--server-control-writes jobs.cancel`. Save a cancellation key before submitting the call.

```sh
changes="$target_dir/debug/examples/durable_changes"
"$changes" --status "$SOCKET" "$SOURCE_REF"
# Use the version from that response to compare against the same Job.
"$changes" --status "$SOCKET" "$SOURCE_REF" "$VERSION"
"$changes" --cancel "$SOCKET" "$SOURCE_REF" "$CANCEL_KEY"
"$changes" --status "$SOCKET" "$SOURCE_REF"
```

The cancellation response is a keyed receipt. If it is lost, recover it with `operations.get` using `CANCEL_KEY`. The status call reports settlement. The SQLite drain can still replay changes committed before cancellation under the original file grant.

To exercise independent watches, lost subscription and cancellation replies, recipient delivery, withdrawal and replay after settlement, build `aw` and `durable_changes`, then run the stock-owner workflow.

```sh
cargo build --locked -p aw-cli --bin aw -p aw-owner-client-example --example durable_changes
python3 examples/sdk-client/test_owner_changes.py --aw "$target_dir/debug/aw" --changes "$target_dir/debug/examples/durable_changes"
```

## Resume an alarm by its saved key

Start the Linux owner with `--server-control --server-control-register-alarm --server-control-alarms --server-socket "$SOCKET"` and its usual Session and provider options. Select an existing Turn on the bound Agent. Save its origin, the alarm registration key and the UTC Unix deadline in milliseconds. The example submits a one-shot alarm with wake disabled.

```sh
cargo build --locked -p aw-owner-client-example --example alarm
alarm="$target_dir/debug/examples/alarm"
origin=$(aw attach --server-socket "$SOCKET" --attach-control-origin)
# Use the id of an existing Turn from aw attach --server-socket "$SOCKET" --attach-snapshot.
turn="$origin/t:$TURN_ID"
"$alarm" register "$SOCKET" "$turn" "$ALARM_KEY" "$DEADLINE_MS"
"$alarm" status "$SOCKET" "$origin" "$ALARM_KEY"
```

After disconnecting or losing a registration reply, run `status` with the saved origin and key on the original owner's socket. It recovers the registration through `operations.get` and asks `jobs.get` for that alarm. If the receipt is missing, verify the host, caller and Agent origin before deciding whether to resubmit the saved request. Pass the returned `version` as the final argument to wait up to 15 seconds for a change. A deadline that has passed can already be completed on the first read. A client that received `unchanged` can wait again with the same version.

```sh
"$alarm" status "$SOCKET" "$origin" "$ALARM_KEY" "$VERSION"
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-alarm "$ALARM_KEY" "$origin"
```

The attached MCP Inspect connection selects the same alarm for `aw_jobs_get`. To register from MCP, use Work with `--mcp-profile work --mcp-writes none --mcp-register-alarm`. Submit `aw_alarm` with `operation_key`, `turn` and the deadline `at` as a decimal string. The owner clock settles the Job while clients are disconnected. Settlement leaves the original Turn history intact.

### Cancel the selected alarm

Start the owner with `--server-control-alarms` and include `jobs.cancel` in `--server-control-writes`. Save a separate cancellation key before you submit the request. To cancel only the revision you observed, pass `value.job.observation.revision` from the status result. Omitting that argument lets the owner decide against the Job’s current state.

```sh
"$alarm" cancel "$SOCKET" "$origin" "$ALARM_KEY" "$CANCEL_KEY" "$REVISION"
"$alarm" cancel-receipt "$SOCKET" "$origin" "$CANCEL_KEY"
"$alarm" status "$SOCKET" "$origin" "$ALARM_KEY"
```

`cancel-receipt` recovers the original `jobs.cancel` receipt with `operations.get` and prints its target `ref` and `state`. When cancellation wins, the receipt is `applied` and the Job reads `cancelled`. When the clock completed the Job first, cancellation against the current revision returns a `rejected` receipt and the Job reads `completed`. A stale expected revision returns a conflict before the owner records a receipt. The registration key continues to recover the original deadline and Job ref in either terminal state.

For an attached MCP client, grant the write on its Work connection and select the existing alarm by its registration key.

```sh
aw mcp attach --stdio --server-socket "$SOCKET" --mcp-profile work \
  --mcp-alarm "$ALARM_KEY" --mcp-writes jobs.cancel "$origin"
```

Use `aw_jobs_cancel` with the alarm’s exact `ref`, the cancellation `operation_key`, and optionally `expected_revision` as a decimal string. Recover a lost response with `aw_operations_get` and that cancellation key. Use `aw_jobs_get` with the saved `version` as `after` to observe how the race settled.

To exercise both consumers against a stock owner with a local provider fixture, build the binaries and run the workflow on Linux.

```sh
cargo build --locked -p aw-cli --bin aw -p aw-owner-client-example --example alarm
python3 -B examples/sdk-client/test_owner_alarm.py --aw "$target_dir/debug/aw" --alarm "$target_dir/debug/examples/alarm"
```


## Qualify a pinned isolated repository worker

On Linux with Bubblewrap and user/mount/network namespace support,
set `AW_TEST_BWRAP`, `AW_TEST_BASH` and `AW_TEST_RUNTIME_DIRS` as for
`test_sandbox_bash.py`. The same stock owner profile accepts
`initial_git_base`; the operator provisions the standalone detached
checkout. Run:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_hosted_task.py --aw "$target_dir/debug/aw"
```

The fixture rejects a wrong commit, ignored foreign file and writable
Git metadata before model dispatch. It then starts the private owner
with its sandboxed Bash and existing Job controls, saves the original
Input and environment selection, discards the submission reply, and
observes a failing test, one repair and the passing retest. It reopens
the original Session with read-only tool authority and recovers the
same Turn, journaled logs and Git Review content/identity without
another model request. Use `--admission-only` to exercise startup
without a kernel sandbox launch. See [profile contract](../../.agents/docs/CLI.md#pin-an-isolated-repository-workers-initial-checkout).

To exercise hard owner loss during the repair, use the same fixture
and runtime with `--owner-loss`:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_hosted_task.py --aw "$target_dir/debug/aw" --owner-loss
```

The test observes a live short stdout page and a journaled running
Process receipt before killing the owner. It verifies descendant
retirement, original interrupted Input/Turn recovery on a new private
socket, retained failed-test and running-Job observations, current Git
Review, new-submission fencing and publication refusal. A visible
repair does not establish completed execution or passing tests.
Finite output not journaled or copied before owner loss is not
guaranteed recoverable; the old JobManager's stream may be unavailable.

These fixtures qualify an operator-provisioned worker, not a hosted
scheduler, remote repository credential setup, or complete durable
finite-stream retention after owner loss.

### Publish a reviewed draft

The [operator-side publisher](publish_draft.py) consumes the original
private task record (the hosted example's `original.json`), current
authorized owner, and an independently reviewed **already published**
head. The operator prepares, reviews, signs and publishes that commit
separately; this example has no Git push, merge or Agent submission
operation. Keep the task, plan and publication intents in a private
operator directory outside all worker mounts. Use one retained state
directory and one unique UUID per approved publication.

The version-1 plan contains:
- `key`: canonical UUID; the exact remote head branch must be `aw/<key>`.
- `owner`, `repo`, `repo_id`: exact GitHub repository coordinates and numeric ID.
- `base_ref`, `base_sha`, `head_sha`: ordinary named base and full 40-character
  commit IDs. The same-repository head must descend from the exact base.
- `turn_id`, `review_id`: original completed Turn and the operator-selected
  Git Review ID. The operator must review the full committed delta;
  the Review ID is a correlation, not a grant or proof of commit content.
- `title`, `body`: exact human-approved PR text, without a reserved
  publication marker.

Set `version: 1`. Supply an explicit `AW_DRAFT_PR_TOKEN` only to the
publisher process, not to the Agent, worker or saved plan. The GitHub
REST adapter uses verified HTTPS to the fixed API origin, no redirects,
credential discovery or automatic POST retry. Choose the minimum
repository-specific read and pull-request write grants. For inspection,
use only current read authority.

```sh
# The path must be <key>.json in the retained private operator directory.
python3 examples/sdk-client/publish_draft.py review \
  --state "$INTENT" --plan "$PLAN" --task "$TASK" --aw "$AW" --socket "$SOCKET"
# Inspect the exact repository/base/head and original task; review the commit.
# Pass the approved digest, or use decline instead of publish.
python3 examples/sdk-client/publish_draft.py publish \
  --state "$INTENT" --plan "$PLAN" --task "$TASK" --aw "$AW" --socket "$SOCKET" \
  --approval-sha256 "$DIGEST"
# Read the same original intent; no task/owner or write permission required.
python3 examples/sdk-client/publish_draft.py recover --state "$INTENT"
```

Review verifies the original idle Agent's exact Input fingerprint and
settled completed Turn without dispatch, verifies the remote repository,
refs and ancestry, and requires no existing PR for that head. Confirmation
repeats those checks, matches the approved digest, and exclusively creates
and fsyncs the immutable intent before the external request. The unique
head and original intent commitment are included in the draft proposal.
Lookup verifies the repository, original head/base SHAs and refs, exact
title/body marker and draft state. Missing, ambiguous, inaccessible or
changed facts remain unknown; never delete an intent or change its
directory/key to retry. A local decline is recoverable without credentials.

This narrow API does not provide a remote compare-and-set between the
last ref read and PR creation. The operator must exclude concurrent
repository/ref/PR writers during admission. A mismatch after dispatch
requires inspection, not automatic close, overwrite or retry. A moved
base/head or edited draft can make exact recovery unavailable.
The local application intent is not an AW execution receipt or a copy of
the remote service's publication state.

The optional real-worker regression uses the same Linux guest/runtime
requirements as the preceding fixture:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_draft_pr.py --aw "$target_dir/debug/aw"
```

It stages only the reviewed repair in an independent disposable clone,
publishes the fixture head to a local bare repository, and runs the actual
publisher against a loopback GitHub-shaped service backed by those real
Git refs. It covers normal creation, a committed draft with a dropped
response, missing outcome, changed ref/receipt, refusal and exact lookup
from fresh processes. This is not a live GitHub authentication or API
qualification and creates no external PR.


## Explicitly resume an unstarted original text Input

Retain the complete original `--attach-submit` JSON (including its
original Input revision) in private application custody. Inspect the
receipt after exclusive owner restart. For a proven unstarted private
text Input only, use the current snapshot instance and idle revision
in the ordinary typed command adapter. For example, given the original
submission file and the current snapshot from the explicitly selected
socket:

```sh
aw attach --server-socket "$SOCKET" --attach-snapshot > "$SNAPSHOT"
jq -n --slurpfile original "$ORIGINAL" --slurpfile view "$SNAPSHOT" \
  '{expected_instance:$view[0].instance, command:{op:"resume_prompt",
     expected_revision:$view[0].revision, original:$original[0].input}}' \
  | aw attach --server-socket "$SOCKET" --attach-command
```

This is an explicit recovery action, not an automatic retry. Review the
original interrupted receipt and confirm its exact original target before
invoking it. Only the transport instance and current idle view revision
are refreshed. The original Input fingerprint, receipt and Turn anchor
remain fixed. The old admission is retained and a single separate fresh
admission is recorded. Refusal does not grant permission to send the
text with a new key. A changed provider, anchor, payload, uncertain
dispatch or a second owner loss remains outside this recovery profile.
See [the native contract](../../.agents/docs/LOCAL-PROTOCOL.md#explicit-recovery-of-an-unstarted-saved-text-input).

The SDK/Store regression exercises actual accepted Actor delivery,
exclusive SQLite reopen, a framed Unix socket, explicit recovery and
the linked settled result, not a provider retry.


## Qualify the production protected remote Workspace

```sh
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_remote_workspace.py --aw "$target_dir/debug/aw"
```

Optional Linux loopback integration: two independent durable AwNodes,
real pair/trust, Workspace writer handoff, portable identity sync and
server-issued remote-view grant; actual web owner HTTP requests and
resident Machine service. Exercises scoped capabilities, Files/search,
a file above 16 KiB, Git inventory/open/retained Review across reconnect,
forged source refusal and target portable identity continuity revocation.
The fixture also exercises legacy one-shot rendezvous, immediate
serving-owner replacement and explicit new-source read. The owner
lists/shows the actual issued grant, confirms concurrent target Store
opening is refused, then stops the target service and revokes that
exact row while the original requester remains live. Continuity
stays active. Immediate restart returns two typed denials with the
resident still running. Fresh explicit device authentication issues
a new grant and target, with old revoked row/target preserved.
No expiry wait, model call, real credential, public service or host
policy change. Concurrent Files/Git requests also exercise the same
configured rendezvous room. The HTTP-only run does not certify
in-place target admin, rendered browser/PTY custody or arbitrary
route-loss recovery.

Optional shipping-renderer exercise (Node with built-in WebSocket,
Chrome and Xvfb installed):

```sh
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_remote_workspace.py --aw "$target_dir/debug/aw" --chrome "$(command -v google-chrome)"
```

The same private two-node fixture seeds one local Session with a
loopback fake provider, then drives the actual embedded Solid app and
a real local PTY using CDP. No browser responses are mocked; one real
capability response is delayed to test stale selection. A sandbox
without system fontconfig must supply a process-local
`FONTCONFIG_FILE`/`FONTCONFIG_PATH` referencing already installed fonts
and a disposable cache. No host font installation or policy change.
See the [owning record](../../.agents/plans/workspace-views/REMOTE-DEVICE-TRUST.md#15-shipping-renderer-target-selection--2026-12-10)
for the executed renderer checkpoint and remaining gates.

Optional actual native Workspace TTY (Linux, no Chrome required):

```sh
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_remote_workspace.py --aw "$target_dir/debug/aw" --native
```

The stock fixture additionally issues a fresh grant for the native
owner, opens independent remote Files and Git scopes via its real
palette, and checks exact draft/caret, local File and live shell
identities. It pins a remote Review, changes the target working file
and verifies the original snapshot; then reads a branch comparison,
selects another worktree, reads its own Review and checks retention
of the old pin. Read-only mutation/feedback/terminal refusal and an
unchanged target index are checked. After exact grant revocation across
target maintenance/restart, both remote Review contexts and the File
become unavailable on explicit refresh, with no fallback. The original
native requester continues with the same Local scope and PTY.
See [§16](../../.agents/plans/workspace-views/REMOTE-DEVICE-TRUST.md#16-native-remote-files-selection--2026-12-10)
and [§17](../../.agents/plans/workspace-views/REMOTE-DEVICE-TRUST.md#17-native-remote-git-and-immutable-review--2026-12-10).
Optional protected Agent/member reader API exercise:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_remote_workspace.py --aw "$target_dir/debug/aw" --agents
```

Seeds actual committed history using a private loopback fake provider,
then performs the same real writer handoff and identity continuity.
An independent Agent-only grant admits exact current branch reads;
private serving-owner history, cross-family operations, wrong identity
and old source are refused. Exact revoke leaves the live requester
unchanged. Two seeded fake-provider completions, no real credentials
or additional model call. See [§18](../../.agents/plans/workspace-views/REMOTE-DEVICE-TRUST.md#18-protected-remote-agentmember-reader--2026-12-10).
The optional shipping renderers are also qualified:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_remote_workspace.py --aw "$target_dir/debug/aw" --agents --agent-chrome "$(command -v google-chrome)" --agent-native
```

Use the private Chrome/Xvfb font configuration on L5. Each renderer
opens a Local File, starts a Local terminal and inspects a remote Agent
through the Session machine filter. Replacing the remote source requires
a new pin. Denial must clear its transcript without moving the Local
file, draft, caret or shell. See [§19](../../.agents/plans/workspace-views/REMOTE-DEVICE-TRUST.md#19-nativebrowser-pinned-remote-agent-documents--2026-12-10).

Two optional variants of the combined renderer command, run separately:

- `--agent-expiry` uses real 80-second test grants instead of explicit
  revoke. A dormant snapshot must go stale first. Refresh near the
  deadline; a successful Chrome reply held past expiry cannot revive it.
- `--member-store PATH` takes the `store` executable printed by
  `cargo test --locked --offline -p aw-store --test store --no-run`.
  Chrome is required. With `--agent-native`, repeat the grant and withdrawal
  on a separate native reader. The SDK helper uses the public Store API
  between exclusive owners to seed a second author's journal and change
  only that branch's View. Session read membership and the device grant
  remain intact. Check old-pin erasure separately from fresh discovery
  after the target source rotates. No live administrative listener.
