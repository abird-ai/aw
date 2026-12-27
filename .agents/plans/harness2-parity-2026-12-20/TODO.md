# Harness² parity — work and verification

Base: `3dd3498545e8c5cc023d49237060d5f9625f7815`

[Design and parity criteria](README.md) · [Research](../../docs/notes/harness2.md)

## Committed

### `ca858f5c` — Batch B, offline H1–H5

Installed native components only. No general parity claim.
[Run and limits](../../docs/SDK.md#run-offline-invoice-trials) ·
[Controller](../../../examples/harness_trials/harness2.rs) ·
[Installed catalog](../../../examples/harness_trials/invoice.rs).
The [A2 fixed comparison](../harness-trial-foundations-2026-12-20/TODO.md#tests-and-verification)
still runs without an editor.

- [x] **H1 — One task.** Four fresh workers, three deterministic edits,
  no selector. A: `draft 500c` → `checked 7.50`. Validate the complete
  installed graph and semantic diff. Failed proposals keep the starting
  revision, count as rejected and cannot teach. No corrective retry.
- [x] **H2 — Two tasks.** B starts at the same base (`draft 400c`).
  Without A's lesson it holds 7.50. With A's lesson it checks row order
  independently and returns 9.10. Reflection retains only a procedure,
  exact revision and support references in the private ordered stream.
  Weak evidence can yield no lesson. No parent State or binding change.
- [x] **H3 — Both K=2 shapes.** Eight executions, six edits, one blind
  selection and one reflection per complete task. Shared probes vs
  sequential revision carry; serial scheduling. Recover original decisions
  without more work. Fallback selection is unsuccessful and cannot teach.
- [x] **H4 — Installed native C1–C8.** Bounded clauses, hold rule,
  Agent-local currency scale, Tool guidance, foreground delegated child,
  lazy invoice-key skill, checked sum helper and versioned Context Hook
  with native visibility restriction. No grant from prose or skill.
  No Process/Node callbacks or generated code in this profile.
- [x] **H5 — Local text adapter.** Ordered subsets, seeded presentation,
  dry run, limited coverage, repeated-base controls, separate provisional
  judgments and cold observation. Equal reservation caps, not equal actual
  attempts. `--resume` retains the controller in process, not a restartable
  service. No user adoption, generalization or Codex comparison claim.

## Uncommitted

**Next:** [Pi and wider product work](../harness-trial-foundations-2026-12-20/PARITY.md#delivery-order).
Preserve the A1 build. Do not wait for or infer approval of H6.

### Independent qualification gates — not part of Batch B

- [ ] **H6a — Generated code.** Requires separate approval and a qualified
  execution boundary. Demonstrate one new helper and one new middleware
  behavior, denied unauthorized effects and factual cleanup. Otherwise
  label support as limited to installed components.
- [ ] **H6b — Real execution.** After explicit provider and spend approval,
  verify one real task end to end. Do not infer quality from a fixture.
- [ ] **H6c — Benchmark coverage.** After data, network and judge approval,
  qualify JobBench, LAB and WorkBuddy Code/Web/Office adapters. Identify
  untested executors and report comparable runs separately from functional
  parity. Keep missing coverage open; no automatic full sweeps.

## Tests and verification

Root dev shell, plain Cargo `-j 2 --offline --locked -p aw-cli`.
Originally run on `760a1aaa` plus local work. At `1b2eb4f4`, reran the
example tests, host control and seed 1 resume in isolation. Same counts
and outcomes below; the controller stayed in process.

- [x] `cargo test … --example harness_trials` **3/3**: lost reflection
  reply without another reservation, future/withdrawn/changed evidence,
  empty and failed selection, rejected proposals, changed/missing catalog
  dependencies, lazy miss, charge and withdrawal.
- [x] `cargo test … --test host_control` **14/14**. Formatting
  (`cargo fmt --all -- --check`), strict `cargo clippy … --example harness_trials -- -D warnings`
  and `cargo build … --bin aw` passed.
- [x] `cargo run … --example harness_trials` passed with default and
  `--no-default-features --features durable`: 10 model attempts, 5 Tools,
  2/2 held-out scores; parent unchanged. No shared product or dependency
  changes here. A1 browser, other cuts and release gates not rerun.
- [x] Same example with `-- --harness2 --seed 1 --resume`: all 7 modes ×
  2 tasks delivered, 7 checked drafts, 28/28 fresh judgments. Recovered
  102 workers (74 exploration + 28 validation); 182 local attempts including
  18 delegated, 62 Tool calls, 2,516 skill bytes, zero paid spend, unknown
  tokens. Rebuilt judgments without redispatch. No live continuation.
- [x] `--harness2 --mode sequential --tasks b,a --dry-run --limit 8`
  previewed 20 requested workers. Durable-only `--harness2 --mode learned,sequential --tasks b,a --limit 20 --resume`
  delivered 3/4, scored 4/8 and reopened 20 workers. The first B had no
  lesson and scored zero; the unfunded pair was missing, not zero.
- [ ] H6 remains unrun. Qualify each authorized external profile separately.
