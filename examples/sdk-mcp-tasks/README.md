# External AW submission Tasks client

This Rust example talks to a **local AW binary** using the pinned rmcp client and
AW's wire DTOs. No Store access, embedded Agent, listener or provider adapter in
the client. `send` is the only command that submits work. `poll` and `recover`
open new stdio connections; neither calls send, cancels a Turn or selects a
replacement operation key.

## Try it (Bash)

Run the native debug examples from the workspace root. Resolve Cargo's target
once in the same shell and checkout as the builds, after setting any
worktree-specific `CARGO_TARGET_DIR`:

```sh
target_dir=$(cargo metadata --locked --no-deps --format-version 1 |
  python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')
```

Build the client and a Tasks-capable AW from this checkout:

```sh
cargo build --locked --offline -j2 -p aw-cli --bin aw
cargo build --locked --offline -j2 -p aw-mcp-tasks-example
```

Use an [existing local Agent](../../.agents/docs/CLI.md#serve-an-existing-agent-over-mcp)
with **no other active owner**. Set `STATE_DIR` (absolute Store path)
and `AGENT_REF` (the original canonical origin, also the target below).
The Inspect profile's
[`aw://origin/agent`](../../crates/aw-mcp/README.md#inspect-the-bound-origin-as-a-resource)
returns `agent_ref`. Keep the same Store, exact branch, caller, configuration
and working directory when reconnecting. Do not substitute “most recent.”

```bash
client=("$target_dir/debug/aw-mcp-tasks-example" --aw "$target_dir/debug/aw"
        --state-dir "$STATE_DIR" --agent-ref "$AGENT_REF")
# If necessary, append your existing --provider-profile and --model-id selection.
# Choose and retain KEY once, before this real send; don't put secrets in argv.
"${client[@]}" --max-polls 0 send --agent "$AGENT_REF" --key "$KEY" --text 'Review the test results.'

# A submitted line contains task_id. Copy it without parsing or synthesizing it.
"${client[@]}" --max-polls 3 poll --task-id "$TASK_ID"

# No task ID because the send reply was lost? Look up the original key, without replay:
"${client[@]}" recover --agent "$AGENT_REF" --key "$KEY"
```

Keep `--agent-ref` fixed even when the target (`--agent`) differs.
Send and poll use Tasks. Canonical recovery uses Inspect: it reads the
original operation without starting a Queue driver. For private recovery
you can instead supply the exact original `--session-id` and `--branch-id`
together; this path still uses Tasks for all commands. Do not infer either
ID from the Agent ref.

The child inherits the environment like a direct invocation of the selected executable.
Use only a trusted AW binary. A real send can wake queued work and incur model
charges. Startup uses the ordinary durable host; read-only **MCP calls** do not
make it a write-free Store opener.

## Reading the JSON lines

- **`submitted`**: the owner disclosed a task handle. Not a Turn answer. If a
  tool returns an ordinary successful receipt instead, `receipt_without_task`
  retains it; the example does not resend.
- **`observation`**: current state of that exact Task. `working` is
  nonterminal. `completed` carries the original `InputSubmission` (settled or
  inspected); an inspection does not prove inference succeeded. `cancelled`
  denotes Queue deletion before claim in this profile.
- **`poll_limit`**: observation stopped locally. Even zero polls after send do
  not undo submission. Use the same handle later. `--max-polls` is a count of
  **tasks/get** requests, 0–16, default 3; standalone zero-budget `poll` does
  not launch AW. The client honors suggested intervals within its 45-second
  request window. Discovery gets 15 seconds separately.
- **`recovery`**: one `aw_operations_get` read, matching key, send method and
  expected target. A null receipt means no retained lookup at that instant,
  **not** “not started.” Recovery neither recreates a task ID nor submits
  again. You can run the same read later.
- Errors/timeouts are not terminal facts. A withheld handle after acceptance
  can still have a receipt. The client closes stdio and gives the owner up to
  10 seconds to drain. On Unix, terminal Ctrl-C interrupts the client, not the
  AW child's process group. On timeout it leaves the child alive rather than killing
  a possibly active Turn. Let that owner exit before reconnecting.

To exercise both paths without a live model, run the fixture twice:

```sh
python3 examples/sdk-mcp-tasks/test_stdio.py --aw "$target_dir/debug/aw" --client "$target_dir/debug/aw-mcp-tasks-example"
python3 examples/sdk-mcp-tasks/test_stdio.py --aw "$target_dir/debug/aw" --client "$target_dir/debug/aw-mcp-tasks-example" --deliver
```

Both runs use a non-primary branch, an isolated Store and a loopback
provider fixture. The first drops the canonical send reply. The second
submits with the saved private pair and exhausts a one-poll budget.
Both recover through the canonical origin and check sibling isolation.

Modern discovery only. Send and poll require `io.modelcontextprotocol/tasks`;
Inspect recovery uses ordinary tool lookup. No legacy protocol fallback
or remote transport.
