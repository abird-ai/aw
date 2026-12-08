# SDK host consumer

The [lightweight executable](src/main.rs) embeds `aw-agent-core` with the example extension and a [local echo provider](src/fixture.rs). No CLI, SQLite, server or HTTP provider dependency.

```sh
cargo run --locked -p aw-sdk-example
```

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

## Resume a guardian review from a specialist’s joined result

Run the [native example](src/specialist_review/main.rs) on Linux with a fresh private directory. All three provider calls use the in-process fixture. No credentials are needed.

```sh
state=$(mktemp -d)
scripts/aw-cargo run --locked --offline -p aw-store --features pipelines,routing \
  --example specialist_review -- "$state" --pause
```

At the pause, one planner call and one specialist Turn have settled. The parent prints the planner operation ID and the digest of the joined answer. Press Enter within the example’s five-minute delegation budget. A fresh process opens the same Store in trusted local direct mode and supplies the parent coordinates, the saved join ID and digest, and the guardian’s fixed routing revision. The Store reconstructs the bounded answer from the child’s original Session and admits the review. A second fresh process reads the same review operation. The parent checks the release receipt before printing the answer.

The expected counters are one child and three settled provider attempts, with nine input and six output tokens in total from the fixture. Omit `--pause` to run unattended. Keep the parent process open through review. Admission checks the original active Turn, writer, provider identity and Store process lease. The example leaves its SQLite Store in the supplied directory.

## Decide a specialist review after the owner exits

On Linux, run the example with `--human` and an empty private Store. The guardian asks for human review. The parent finishes its Turn and exits with a JSON record containing the review ID, parent Session, branch and digest. The joined text stays in the Store.

```sh
scripts/aw-cargo build --locked --offline -p aw-cli --bin aw
scripts/aw-cargo build --locked --offline -p aw-store --features pipelines,routing \
  --example specialist_review
aw=target/debug/aw
host=target/debug/examples/specialist_review
state=$(mktemp -d)
ticket=$(mktemp)
"$host" "$state" --human > "$ticket"
review=$(jq -r .review_id "$ticket")
session=$(jq -r .session_id "$ticket")
branch=$(jq -r .branch_id "$ticket")

"$aw" review pending "$session" "$branch" --state-dir "$state" --output-json
"$aw" review approve "$review" --state-dir "$state" --output-json
"$aw" review show "$review" --state-dir "$state" --output-json
"$host" release "$state" "$review" "$session" "$branch"
```

Use `deny` in place of `approve` to withhold the evidence. A fresh CLI process authenticates the original OS user for each command. If the decision reply is lost, `review show` returns the recorded `approval.state`, deciding user and timestamp. Approval leaves the release field empty until the parent requests the evidence. The native host supplies its configured parent invocation identity and the saved Session and branch to `review_release`. While the source remains readable, repeating the release returns the same receipt and the exact joined text. If the source owner withdraws access to an imported note, the receipt remains visible through `review show` and the Store withholds the derived text.

Run both outcomes and discard real decision and release replies with the [consumer check](test_specialist_review.py). Each Store records one child and three fixture calls, all before the original owner exits.

```sh
python3 -B examples/sdk-host/test_specialist_review.py --aw "$aw" --example "$host"
```
