# SDK host consumer

The [lightweight executable](src/main.rs) embeds `aw-agent-core` with the example extension and a [local echo provider](src/fixture.rs). No CLI, SQLite, server or HTTP provider dependency.

```sh
cargo run --locked -p aw-sdk-example
cargo run --locked -p aw-sdk-example --features media
```

The second invocation submits text and the existing short WebM clip in order.
The fixture echoes the transcript and encoded size, not a video interpretation.
Both paths use the same cancellation token and preview sink (stderr). Only the
accepted final text goes to stdout.

## Preview a history prefix without changing it

`cargo run --locked --offline -p aw-sdk-example --example prefix_outline` runs three local echo Turns. The [native Compactor](examples/prefix_outline.rs) sees only the two older attempts. It returns a text outline; the host reports the checked prefix digest and all three original Turns. No summary request, journal write or automatic context insertion occurs on preview. The host must authorize the history and the output audience before using this API.

## Review a snippet through a TypeScript package

[Run the integrated example](../process-extension-ts/README.md#run-one-installed-review-package)
with Node 24. [process_review.rs](src/process_review.rs) installs one ABI 3
offer, binds a journaled Agent, projects a host-approved View and supervises
a Handler while an Action records the Tool's finding count. Try `--stdin`
with your own code, `--lose-reply` to inspect a committed write after timeout,
`--reload` to add line locations on the next Turn under a new Tool grant,
or `--withdraw` to remove and explicitly reinstall the package without
losing its findings or pending receipt.
The separate `aw-host` example target keeps these dependencies out of the
lightweight executable.

## Change the next Turn’s Route

The [native example](src/native_harness.rs) uses the same fixture and public `aw-host`, `aw-control`, `aw-store`, `aw-store-api` and `aw-agent-core` APIs. Its Cargo target belongs to `aw-host` so only this run needs the `service,harness` features and SQLite. On a host with private Store support:

```sh
dir=$(mktemp -d)
cargo run --locked -p aw-host --features service,harness --example native_harness -- "$dir"
```

- Start one Agent with an empty Toolset, a pass-through Context program and the original loop Strategy. Resolve two exact Routes against one local account authorized for the fixture models `echo` and `review`.
- Bind the default candidate, prompt, then activate the custom Route with the observed binding revision and prompt again. Both calls stay in process; no API key, listener or live endpoint.
- The fixture reports the model it actually received. After activation, `for_turn` reads both admissions from the original journal: `Turn 1 binding: 1; Turn 2 binding: 2`.

Use a fresh private directory each time. The example leaves its disposable Store there for inspection; remove it when finished. This is direct native activation, not attached Control or MCP.

To embed the same example outside this workspace, copy `src/native_harness.rs` as `src/main.rs` alongside `src/fixture.rs` (also copy `src/timing.rs` and `src/timing/` to run the opt-in tests). Use path dependencies on the five AW crates above from the same checkout (`aw-host`: `service,harness`; `aw-control`: `wire`), plus Tokio with `macros,rt`. Run with `cargo run -- "$dir"` and a new private directory. [SDK guide](../../.agents/docs/SDK.md).

### Local timing comparison (optional)

```sh
AW_TIMING_DIR=$(mktemp -d) cargo test --locked -p aw-host --features service,harness \
  --example native_harness -- timing::admission_and_observation --ignored --exact --nocapture
```

The [probe](src/timing.rs) alternates two Agents: unbound and bound to the default graph. They share a Store and provider, with separate session journals, matching limits and identical prompts. It prints medians (µs) from prompt entry to `Started` **after journal admission, before inference** (15 Turns per window), and for an authorized `for_turn` read of Turn 1 (31 warm reads at histories of 16 and 48 Turns). The unbound read returns `None`; the bound read verifies the exact original pin. Setup, activation and provider completion aren't timed. Repeat in fresh directories; no timing threshold.

For [Hook width](src/timing/width.rs), run the same command with `timing::width::prepared_hook_width` and a new directory. One idle Agent switches among 0, 4 and 16 selected pass-through Prompt Hooks from one checked installation. A fourth selection has 16 Tool-stage Hooks: the same width but no interested callbacks for this prompt. The four roots, account, provider and prompt stay fixed. The probe checks callback counts and historical Turn pins. After a warm cycle it reports 15-sample medians per selection (µs), interleaved so each follows every other equally often:

- `resolve`: native `FrozenComponents::prepare` on an owned draft; inventory registration and durable candidate creation excluded.
- `preflight`, `publish`: Store `host_harness_activate_prepare`, then `PreparedHarnessActivation::commit` with a fresh key and expected binding. The latter includes the transaction, authority/epoch checks, binding update and receipt; it is **not isolated SQL CAS time**.
- `install`, `start`: catch up the idle receiver with `restore_with_preparation`, then measure `prompt` to journaled `Started`. The binding read between publication and catch-up is outside both timers. This staged path does not measure `activate_native` as a whole.

## Configure a reviewer or planner

Use an ordinary Agent with a prepared harness revision. Give it the instructions
and tools its task requires, within the host’s grants. The caller interprets
the result and decides when another Agent or a human should act.

The [funded child consumer](../sdk-client/README.md#select-a-harness-for-an-owner-funded-child)
uses the same constructor for a reviewer and a planner. The
[attached child example](../sdk-client/README.md#select-a-prepared-harness-for-a-private-child)
changes one child’s instructions between Turns and recovers its binding from Rust and MCP.
