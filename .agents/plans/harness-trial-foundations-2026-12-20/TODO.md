# Daily coding and isolated trials — work and verification

Base: `3dd3498545e8c5cc023d49237060d5f9625f7815`

[Architecture and owners](README.md) · [Codex / Pi split](PARITY.md) · [Harness² results](../harness2-parity-2026-12-20/TODO.md)

## Committed

- `bd9f681f` — recover a lost State reply, restart the exact child and
  explicitly reload a changed package without replay.
- `1f309871` — reject withdrawn Tool epochs before starting a candidate.
- Existing baseline, not completion of this plan: [local coding features](PARITY.md#codex-strong-local-pieces-not-complete-daily-delivery),
  native candidate preparation, exact admission, paired membership and
  provisional scoring.
  See the [SDK](../../docs/SDK.md#compare-two-native-revisions-without-activating-either).
  The local routing cleanup is not a dependency.

## Uncommitted

**Full 0.17.0 installed at `~/.local/bin/aw` on A1 and L5.**
[Launch, demo and reopen](../../docs/BROWSER-WORKSPACE.md#use-aw-for-daily-coding)
with a fresh v81 State. On A1 refresh `target/aw-daily/aw` explicitly with
[`scripts/build-daily.py`](../../../scripts/build-daily.py); ordinary
Cargo builds leave this copy alone. Live use still needs an authorized
task, repository and provider.
A2 and [B](../harness2-parity-2026-12-20/TODO.md) passed offline.
[Pi host integration](#pi-host-integration) passed for one installed package.
Native reload and local withdrawal use an explicit set of original Actors
on one Store. Prioritize coding blockers.

### A1 — Usable coding path first

- [x] **Run the [daily coding loop](README.md#a1--replace-codex-for-daily-coding) in stock AW.**
  Open the intended repository and model, inspect code, reproduce a failure,
  review a proposed change, run the fix and tests, inspect the diff and
  reopen the Session for more work. Fix concrete blockers in one sweep.
- [x] **Unify control and recovery.** Combine progress, exact steer,
  separate queued Input, clarification, draft preservation, approval,
  stop and reconnect on the original owner. Keep accepted, running,
  settled and unknown distinct. No new engine or schema.
- [x] **Unblock parallel UX.** Hand over the working build and tested
  launch/reopen steps with prerequisites, a repeatable task and limits.
  Preserve that usable path through A2 and B. Do not wait on polish.
- [ ] **Confirm real use with the user.** On an authorized everyday task
  and follow-up, record any reason to switch back to Codex. Fix blockers
  first. Keep this open if real provider or repository access is pending;
  do not hold unrelated offline work on external access.

### A2 — Trial foundations alongside UX

[Public example](../../../examples/harness_trials/main.rs) · [Run and limits](../../docs/SDK.md#compare-two-native-revisions-without-activating-either).
Only the application and its Cargo target were needed. No changes to
shared execution, Store or disclosure contracts for these trials.

- [x] **F1 — Matched executions.** Compose the public durable router and
  Actor owner in one offline example. Run one fixed local task on two
  private Agents under exact revisions, without giving either Agent
  authoring rights. Show the instruction-only
  diff and distinct admitted outcomes; a forbidden edit must not dispatch.
- [x] **F2 — Isolation, limits and restart.** Independently mutate trial
  State without changing the sibling or production value. Refuse the
  first over-budget submission before effect. Lose a reply, reopen and
  recover the original execution without another model or Tool invocation.
  Verify cancellation/unknown handling with the existing membership cases.
  A queued Input, a waiting call and an unresolved effect must not receive
  the same recovery action. No implementation of owner-loss continuation.
- [x] **F3 — Evidence.** Give a consumer enough authorized evidence to
  distinguish a failed Tool from a missing observation. Bound output,
  identify gaps and refuse stale release after withdrawal. The judge's
  private fact must not appear in the worker or editor view. Use the same
  historical Turn and authorized evidence as a non-learning reader.
- [x] **F4 — Independent check.** From one fresh paired comparison recover
  membership and rebuild the provisional result under current authority;
  show correct coverage and unchanged parent binding. Publish the minimal
  supported API example in the SDK docs. No new optimizer dependency.
- [x] **Integration sweep.** Migrate affected callers together. Exercise
  A1 coding and trial use of each changed owner; remove temporary
  bridges. Once green, continue directly into [Batch B](../harness2-parity-2026-12-20/TODO.md).
  Do not wait on UX polish, general HP-7/8, live comparison or release work.

### Pi host integration

- [x] [List and select Pi session leaves](../../docs/CLI.md#42-saved-history-and-recovery).
  `session pi-leaves` lists candidate IDs, lines and default selection offline.
  Five codec tests and isolated CLI checks covered sibling omission, branch-local
  edits, default selection and local binding. Import rejects invalid selections
  and malformed selected ancestry before Store creation. No full-tree migration,
  inherited system authority or effect replay.
- [x] Maintain an Action-only Process as one installation. Verified lost
  State response, exact restart and atomic withdrawal with the original CAS.
  The Node Action and Actor tests also refused replacement with an
  unsettled parent. Replacing a package does not settle its effects.
- [x] [One selected TS package](../../../examples/process-extension-ts/README.md#run-one-installed-review-package)
  through the real ABI 3 host: Agent Tool and veto, authorized View, typed
  Store State and separate Action grants. Two nested calls, busy sibling
  refusal, timeout after commit, Handler suspension, exact-offer restart,
  retained receipt and explicit ACK. No second registry, new protocol or grant.
- [x] [Native changed-generation reload](../../docs/SDK.md#reload-a-configured-live-abi-3-package).
  Host-configured implementation changes only. Retain original State and
  Handler contracts; replace executable handles in one generation. Drain
  the Agent, exact Tool selections, readers and native executor pins;
  authorize a fresh Agent and reattach delivery explicitly.
- [x] [Single-Actor work drain](../../docs/SDK.md#fence-a-package-used-by-one-durable-actor).
  Assign before admission. Hold the original Service, Runtime and durable
  writer through replacement, never across candidate I/O. Require both
  Job settlement and independent worker release. No inferred recovery.
- [x] [Configured local withdrawal](../../docs/SDK.md#withdraw-a-configured-live-abi-3-package).
  Remove one live offer's exact registrations together. Preserve Store
  values, pending receipts and Tool epoch requirements on reinstall.
- [x] [Shared local package](../../docs/SDK.md#fence-a-package-shared-by-durable-actors).
  Select original Services before admission. Hold every admission gate,
  each distinct Runtime and one Store transaction through publication.
  Either Actor's work blocked reload and withdrawal after Agent drop.
  `AgentProcess::replace(&mut self, …)` retains the full inventory across
  generations, not the old executable keys, bindings or grants.
- [x] [Pre-launch checks and exact restart](../../docs/SDK.md#restart-one-retired-abi-3-member-set).
  Reject known Tool, Hook, View and Action pins before candidate execution.
  Live reload also requires idle Handlers. After shared loss, drain the
  original owners and restart only the exact offer without replay.
- [ ] [Wider reload and withdrawal](../live-programmable-harness-2026-11-28/AUTHORING.md#reload-packaging-and-acceptance).
  Remote selection and semantic operation recovery need their own
  authorization. No automatic owner discovery or foreign compatibility claim.

## Tests and verification

- [x] **Daily Full · `b057f1ea`.** A1 `scripts/build-daily.py`, locked
  offline with installed Rust 1.95 (pinned Nix shell unavailable offline).
  Full schema and two native PTY cases passed: browse and cancel setup,
  first draft with a pinned file and loopback model. Both installed copies
  matched the separate daily binary; version, Workspace, web and Agent help
  passed. A1 installed `aw w` → clean exit → `aw --session-resume
  --output-print FollowUp` in a private `daily-v81` fixture: same
  Session and binding, two Turns and two loopback requests. Prior answer
  present; pinned preview absent. SQLite v81 `quick_check` OK before
  and after. No shell changes or later source work installed.
- [x] A1 `test_web_approval.py` against the installed AW: Chrome/Xvfb and
  `--native` passed. Repair, retest, Git Review, approval recovery and
  stale-write refusal. Browser Stop, cold inspection and explicit
  continuation passed. Disposable projects and loopback only.

- [x] **Daily Full 0.17.0 · L5 · 2026-12-30.** `scripts/build-daily.py`
  built and refreshed an independent executable. `test_web_approval.py`:
  Chrome, HTTP and `--native` passed on this copy. A stopped question
  blocked switching; switching first retired the socket. Save the ID and
  reopen the original Agent. Verified inspection without a pending
  follow-up, then an explicit new answer. One edit throughout. Loopback
  model and disposable checkout only, not the live-use check.

- [x] **Opt-in owner checks · `f99cbb37`, `b59f50b3`.** Isolated Linux binaries
  from the [workspace run](../session-workspace-ux/TODO.md#tests-and-verification),
  `--ignored --test-threads=1`. Node 24.20: `extension_settings` (1),
  `actions` (5), `agent_members` (4), `jobs_list` filters `action_read::`
  and `cancel::` (2) passed. The original Process stop receipt survived
  reply loss and reopen. SQLite 3.53.3: `native_source_rpc` filter
  `empty_baseline::` passed. A publication fault preserved task custody
  for explicit recovery or abandonment. No provider request.
- [x] **Offline recovery · 2026-12-27.** Linux, locked/offline, isolated
  fixtures. `test_web_approval.py` over HTTP and `--native` each recovered
  three decisions after restart (repair, decline, stale write). The three
  shared-package maintenance and reload checks passed. `harness_trials`
  scored 2/2 without replay. Both `aw-host --features pipeline-strategy
  --example plan_work_review` tests passed; the executable emitted only
  on two approvals. A second-step refusal reported `approval_denied`.
- [x] **Combined loss and reload.** Ran the `aw-host` example
  `process_review --lose-reply --reload` with Node 24, built offline
  with `process-handler-events,process-views,aw-extensions/store-state`.
  Fixture and clean stdin passed. The exact restart saw zero Tool calls,
  the incompatible reload failed, and the approved Tool required epoch 3.
  Two Turns retained the original Tool result, State sequence 1 and
  one delivery through final ACK. Default, individual modes and nine
  `process_handler` tests passed. Child loss only; no host restart.
- [x] **Withdrawn Tool epoch.** An unavailable executable exposed late
  rejection on reinstall. Reject epoch 8 before discovery, keep revision 4
  intact, then install epoch 9 without reviving old keys. Node 24
  `aw-extensions --test agent_members -- --include-ignored`: four passed
  each with default and all features. Core `capability_sources`: 11 passed,
  including publication-time rejection in a single update.
- [x] **Guard continuity.** Root dev shell, `-j 2 --offline --locked`.
  `cargo test … -p aw-cli --lib --test jobs_list -- actor_owner::tests::process_maintenance
  process_reload::` 3 passed. Dropped external Service and inventory handles.
  A second-Actor reservation after restart blocked live reload and withdrawal
  before launch; a first-Actor reservation after reload blocked withdrawal.
  Release allowed explicit retry without callback replay. `harness_trials`
  scored 2/2 with no replay; `cargo fmt --all -- --check` and scoped
  `git diff --check` passed. `cargo clippy … -p aw-cli --lib --test jobs_list
  -- -D warnings` passed on the combined candidate after flattening the
  connection key cleanup guard.
  Rebuilt `aw-cli --bin aw`. The Chrome command below initially timed out:
  the fixture expected the unstaged row itself instead of its container.
  Selecting the visible group's nested `calc.py` passed Git Review, pinned
  report, summary receipt and cold Session recovery on the same binary.
  `--native` passed repair, decline, stale edit and restart. Daily unchanged.
- [x] **Shared loss and pre-launch checks.** Root dev shell, Cargo
  `-j 2 --offline --locked`, disposable namespaces, Node 24.
  `cargo test … -p aw-cli --test jobs_list process_reload::` 2 passed:
  no candidate started while pinned, no replay after an unknown Action
  outcome. `aw-extensions --features store-state,native-ui --test actions
  --test agent_members -- --include-ignored --skip sandbox` 19 + 4 passed;
  `aw-host --features process-handler-events,process-views,aw-extensions/store-state
  --test process_handler -- --include-ignored` 9 passed. Core and Extensions
  `--lib` 150 + 12 passed, account contention benchmark ignored.
  No sandbox qualification.
  `process_review` with the same host features passed `--reload`,
  `--withdraw` and `--lose-reply` separately, each acknowledging the original
  delivery at State sequence 1. Rebuilt `aw-cli --bin aw`; the Chrome
  command below passed through cold recovery with the local fixture.
  Daily build unchanged. Strict Clippy passed for Core, Extensions and CLI
  (`--lib --test actions --test agent_members --test jobs_list -- -D warnings`),
  as did `cargo fmt --all -- --check` and scoped `git diff --check`.
- [x] **Shared package.** Root dev shell, Cargo `-j 2 --offline --locked`.
  `cargo test … -p aw-cli --lib --test jobs_list -- actor_owner::tests
  process_reload:: --include-ignored`: 34 Actor tests and the
  [two-Actor regression](../../../tests/jobs_list/process_reload.rs) passed.
  Covered shared Runtime locking, pending Input, foreign Store and duplicate
  refusal. Separate layouts, both drain orders: either detached Bash Job,
  a reservation during describe or an unreleased worker blocked reload and
  withdrawal without changing the original Hook or either Bash grant.
  Explicit retry advanced the registry once; explicit withdrawal once more.
  No replay. Remaining Jobs (`--include-ignored --skip resume_a_binary_copy
  --skip process_reload::`) 27 passed. `aw-store --lib -- job_exposure::tests
  agent_input_plan::tests` 6 passed. Binary copy not run.
- [x] **Shared-package integration.** Reran `process_reload::` with both
  parked Hook states and an idle check during describe. Rebuilt `aw-cli --bin
  aw`; `python3 -B examples/sdk-client/test_web_approval.py --aw
  "$PWD/target/debug/aw" --chrome "$(command -v google-chrome)"` passed
  through cold recovery. Daily binary untouched. `cargo run … -p aw-cli
  --example harness_trials` passed: 2/2 scored, no replay, parent unchanged.
  [Review host](../../../examples/process-extension-ts/README.md#run-one-installed-review-package)
  `--reload`, `--withdraw` and `--lose-reply` passed separately, retaining
  sequence 1 and acknowledging the original delivery. `cargo test … -p
  aw-agent-core -p aw-extensions --lib` 150 + 12 passed, one ignored.
  `aw-extensions --features store-state,native-ui --test agent_members --
  --include-ignored` 4 passed with Node 24. `cargo clippy …` for these
  libraries, Store and CLI with `--lib --test jobs_list -- -D warnings`,
  `cargo fmt --all -- --check` and scoped `git diff --check` passed.
  Initial offline Nix shell cache miss resolved via normal `nix develop
  -f dev.nix default`; Cargo stayed locked and offline. Not a workspace
  or release sweep.
- [x] **Local withdrawal.** [Review host](../../../examples/process-extension-ts/README.md#run-one-installed-review-package)
  `--withdraw`: an attached Handler blocked removal until suspended.
  The withdrawn State binding failed even after explicit reinstall. Fresh bindings
  exposed the original count at sequence 1 and the same pending receipt;
  one journaled Turn, no replay. `--reload` and `--lose-reply` also passed.
  `aw-agent-core --test capability_sources` (11) checked atomic removal,
  rollback and source epochs. Mixed Action and Agent member tests checked
  foreign roots, native State pins, UI and stale handles. Repeated the
  Jobs suite below with withdrawal during a parked result, after Agent
  drop with a detached Process, and after successful reload. Core and
  Extension libraries: 151 + 12 passed. Agent members: 4 with and 4
  without native UI. Actions, Handler and Service: 19 + 9 + 10 passed.
  Scoped Clippy (`-D warnings`), formatting and diff checks passed.
  Chrome timed out rendering the failed command output before Steer;
  the full coding and recovery scenario passed on an isolated rerun with
  unchanged `target/debug/aw`. Browser timing cause not established.
- [x] **Durable drain.** [Real Prompt gate and Bash Job](../../../tests/jobs_list/process_reload.rs):
  refused before describe while parked, resolved but unconsumed, or
  detached after Agent drop. A new reservation during describe blocked
  the swap. Original handles remained valid. Explicit worker release
  allowed one replacement without replay. With `AW_BASH`, `AW_NODE` and
  Cargo `-j 2 --offline --locked`, `aw-cli --test jobs_list -- --include-ignored
  --skip resume_a_binary_copy` passed 28 (copy example not run).
  `aw-cli --lib actor_owner::tests` passed 33, including both Hook states
  after Turn cancellation. `aw-store --lib job_exposure::tests` passed 4.
- [x] **ABI 3 correlation.** The Actions gate caught an extra reply crossing
  the idle check and answering a sibling. Host IDs now increase with gaps;
  peers echo the exact ID. Both immediately buffered and delayed previous-ID
  + 1 replies retained the first result and retired the connection.
  Reran Actions, Agent members, Handler and Service: 19 + 4 + 9 + 10 passed;
  the TS review host repeated two Turns and one ACK with `--reload`.
  Core/Extensions libraries passed 162 (contention measurement ignored).
  Scoped Clippy `-D warnings`, formatting, diff checks and the rebuilt
  `target/debug/aw` Chrome coding and recovery check passed.
- [x] **Live reload.** Same host, `--reload` alone and with `--stdin`:
  old Tool output unchanged, new output with first line or clean verdict,
  two journaled Turns, one State write, one accepted delivery. Rejected
  incompatible semantics, wider ports, retired peer and live/weak pins.
  The shell peer recovered the new revision after loss. No durable
  continuation recovery or remote command exercised.
- [x] **Installed TS review.** [Run commands](../../../examples/process-extension-ts/README.md#run-one-installed-review-package)
  with Node 24, Cargo `-j 2 --offline --locked`. Both normal and lost-reply paths
  retained one journaled Tool, one State append and one acknowledged receipt.
  Two flagged lines on mixed line endings, zero on `findings.mts`; accepted
  8 KiB, refused 8 KiB + 1 and invalid UTF-8. Local inference fixture,
  in-memory SQLite; no live model, stock CLI attachment or host crash claim.
- [x] `node --test examples/process-extension-ts/sdk.test.mjs` 20/20;
  `deno check --no-npm --no-remote --no-lock --no-config examples/process-extension-ts/agent.mts`.
  With `AW_NODE` and `--include-ignored`, `cargo test -p aw-extensions -p aw-host
  --features aw-host/process-handler-events,aw-host/process-views,aw-extensions/store-state,aw-extensions/native-ui
  --test actions --test agent_members --test process_handler --test service`
  passed 19 + 4 + 9 + 10. `cargo test -p aw-agent-core -p aw-extensions --lib`:
  150 + 12 passed, one ignored. `aw-agent-core --test capability_sources`
  11/11 including inactive catalog preflight. Scoped Clippy with warnings
  denied, formatting and scoped diff checks passed.
  Rebuilt stock `aw`; repeated the A1 Chrome coding and recovery check.
- [x] **Provider follow-up (offline):** [Shared presets and limits](../../../crates/aw-providers/README.md#choose-a-provider)
  in `target/debug/aw`; retained A1 binary unchanged. All 34 Rig registry
  selections mapped; Azure resource setup and existing subscription flow.
  Provider/media, HTTP, core, settings/setup and account
  tests passed (266; one contention measurement ignored), web tests 205/205.
  Full build, fmt and strict Clippy passed; minimal/stateless checks passed
  with two existing dead-code warnings. Chrome verified selection, credential
  reset and renamed preset defaults. Repeated A1 Chrome and native approval
  workflows on the registry build. No live accounts, billing or service
  acceptance verified; real-use gate remains open.
- [x] **Named connections (offline):** [47 fixed profiles including ZeroGravity](../../../crates/aw-providers/README.md#connect-local-runtimes).
  CLI refreshed, listed and dispatched one model ID across four isolated
  loopback fixtures (two Ollama, llama.cpp and ZeroGravity protocols).
  Chrome saved two Ollama instances with separate key references and
  unchanged default. 115 focused Rust and 205 web tests passed; build,
  fmt, strict Clippy and reduced checks passed with the same reduced warnings.
  Review: private Ollama/Responses tool follow-ups and Chrome destination
  reset passed. Provider tests 94/94, isolated browser tests 205/205.
  Workspace run interrupted in Store (2,107 passed, 22 ignored, one stale
  Settings assertion). Replaced it with picker and API checks; all 6 Settings
  and 9 HTTP tests passed on rerun. Full workspace completion unverified.
- [x] **A1 build:** `npm run build --prefix web` (locked dependencies
  present), `cargo fmt --all -- --check`, `cargo build -j 2 --offline --locked -p aw-cli --bin aw`.
  Full Linux 0.15.0; retained and compared `target/aw-daily/aw` to
  `target/debug/aw`. Not signed, installed or deployed as a release.
- [x] **A1 owners:** `python3 -B examples/sdk-client/test_web_approval.py --aw "$AW_BIN"`
  passed separately over HTTP, `--native` and `--vscode` (1.150.0 desktop).
  Original fixture failed before approval: retired model precondition.
  Kept `write` strict; the owner binds independently readable bytes to
  the decision. Concurrent edit survived a stale approval; recovered
  all decisions after restart. [Limits](../../docs/BROWSER-WORKSPACE.md#approve-a-native-file-write).
- [x] **A1 browser:** same script with `--chrome "$(command -v google-chrome)"`
  passed the [combined workflow](../live-programmable-harness-2026-11-28/CODEX_PARITY.md#interactive-coding)
  on that build. Disposable Git, loopback fixture, Chrome/Xvfb, Bash
  and write approval. Grep/read, visible failed test output, steer,
  queued follow-up, independent Job during clarification, draft retained,
  decision reply lost, reload, one write, passing retest, unstaged diff,
  declined revert (no write), Stop. Native snapshot ID reopened the four
  Turns without another provider request. Not owner-death continuation,
  a live provider comparison, remote access from pvl-a1 or user adoption.
- [x] **A1 regressions:** `cargo test --offline --locked -j 2 -p aw-tools -p aw-tools-adapter --lib`
  (708), strict Clippy for those and `aw-cli` (`--lib --bin aw`),
  `cargo check --locked --offline -p aw-cli --no-default-features` each
  with `--features web` and `--features minimal` (dead-code warnings),
  `node --test tests/web_*.test.mjs` (205), `python3 -B tests/release_output.test.py`
  (8), scoped `git diff --check`. Not the full release gate.
- [x] Pre-plan baseline only: `cargo test -j 2 --offline --locked -p aw-cli --test host_control state_coexistence::paired::`
  passed 5/5 during [research](../../docs/notes/harness2.md#verification-and-limits)
  on the base plus local routing changes. Not a pass for F1–F4.
- [x] **A2:** `cargo run -j 2 --offline --locked -p aw-cli --example harness_trials`.
  Instructions only, larger Tool allowance rejected. Private State
  `40 → 42` on both arms, results `42` and `total=42`. Failed `add`
  distinguished from absent detail after reopen. Withdrawing the
  example's editor release during inspection blocked it and later reuse.
  Two fresh held-out members scored 0 and 10,000 bps; missing ≠ zero.
  Sixth reservation refused before queueing. Cold observation recovered
  the report, public answer and unchanged parent binding. No redispatch:
  10 offline model calls, 5 Tool calls. Token and price coverage unknown.
  Read-only reopen, no live continuation or restoration of private State.
- [x] `cargo test -j 2 --offline --locked -p aw-cli --test host_control`
  14/14 including `state_coexistence::`, [paired](../../../tests/host_control/state_coexistence/paired.rs)
  and [membership](../../../tests/host_control/state_coexistence/membership.rs):
  child effect unknown, original member after loss, cancellation of a
  parked Turn, and ordinary stdio, Input, Task and model readers.
- [x] **A2 integration:** example passed with default features and
  `--no-default-features --features durable`. Passed `cargo fmt --all -- --check`,
  scoped `git diff --check`, `cargo clippy --locked --offline -j 2 -p aw-cli --example harness_trials -- -D warnings`,
  default `aw` build (identical to retained A1 executable) and
  `cargo check --offline --locked -p aw-cli --no-default-features --features minimal`
  (two dead-code warnings in `src/lib.rs`). No dependency changes.
  Full workspace/release gate not run.
