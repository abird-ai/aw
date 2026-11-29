# Next agent — AW live programmable harness foundations

Use **dotlink---l5 as the ONLY source-authoring connector**.

Continue AW in:

- AW: `/home/pvl/spaces/abird/src/aw`
- Related dotlink: `/home/pvl/spaces/abird/src/dotlink`

The historical frozen `dotlink-017-mounts` checkout was absent at the last audit. Its physical Sandbox/release freeze remains binding; do not recreate it or switch hosts.

## 1. Acquire complete project context

Read in order, relative to AW:

1. `AGENTS.md`.
2. `.agents/plans/README.md` and only the active DL-200 ownership line in `.agents/plans/TODO.md`.
3. `.agents/docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-29.md` — §§0–11 first; §12 and Appendix A preserve the complete historical reading map, and Appendix B has full commit identities.
4. `.agents/plans/live-programmable-harness-2026-11-28/README.md`.
5. The same plan's `DESIGN.md`, `IMPLEMENTATION.md`, `FOUNDATIONS.md` and `API_AND_PROTOCOLS.md`.
6. The same plan's `TODO.md`, including the uncommitted ordered-Hook section and every relevant dated checkpoint.
7. The same plan's `AUTHORING.md` and `LEARNING_AND_DELIVERY.md` for the complete shared contract and later independent phases.
8. Relevant DL-200 `README.md`, `SPEC.md`, `IMPLEMENTATION.md` and `TODO.md` under `.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/`.
9. Actual affected source, tests, scoped worktree diff and current jobs.

Live source, Git and executed tests outrank dated prose. The new handoff preserves original AW history, all 143 archived design records, the complete DL-200 cumulative chain, the three bridge commits and all 25 live-harness checkpoints. Use its exact historical paths; do not reconstruct architecture from memory.

## 2. Resume the uncommitted native resolver and routing checkpoint

Last verified HEAD:

`484c75ccfd0423397211f28f6edbddc17f3053f8`
(`feat(hooks): register exact native revisions for harness composition`), branch `main`.

The ordered-Hook slice, trusted original-driver native resolver and exact routing Hook admission are **uncommitted**. Revalidate the current scoped Git paths rather than relying on the older path count. The initial handoff turn changed documentation only; later continuations completed validation, resolver support and routing admission. Read the newest live-plan TODO checkpoint before following historical pending-work notes.

Current implementation:

- Harness schema 2 has an explicit ordered list of exact Hook references, maximum 32.
- Schema 1 retains original canonical bytes/digest; absent, empty and null selections have distinct validated behavior.
- Checked native snapshots retain actual Hook implementations.
- The original Agent executes fixed host Hooks first, then a replaceable managed Turn suffix.
- Native replacement reuses existing expected-binding CAS, authority, replay and continuation/admission guards.
- Every unchanged nonselected binding and its complete dependency list remains exact.
- `activate_installed` still requires unchanged schema/selection/graph. Configured original drivers optionally use `HarnessResolver` and opaque checked `NativeHarnessPreparation` for changed selections through the same shared/attached/MCP activation request.
- Resolution runs outside admission; original replay/current authority/CAS/lifecycle/busy checks remain authoritative. Replay and unchanged composition skip resolution.
- Cold activation retains old Hook Arcs and native candidate custody until after the admission mutex is released. Ordinary Turns allocate no retention buffer and clone no Hook chain.
- Routing now captures the adopted Agent's exact Hook chain, original binding and native custody. Its original journal validates the scope before Hooks and at paid admission; unsupported journals fail closed. Explicit fixed executors remain supported.
- Routing admission provenance is a private local fact, read through `routing_harness_admission` under current original-owner/candidate authority. It is excluded from generic event pages and semantic sync; historical source constraints are not backfilled as execution evidence.
- Other auxiliary executors retain fixed host Hooks until their own exact admission contract exists.

The prior resolver continuation passed the **30-test** native preparation/admission, control/schema and core SDK suite. The preserved slice's adapter/Store checks passed 25 executions covering 24 distinct tests. The expanded original-driver scenario passed with actual attached Rust plus MCP and with MCP alone, including competing activation during paused resolution, missing/wrong native preparation, rollback, replay and compatible updates.

The latest routing continuation passed **21 distinct tests** across core routing (2), Store routing (9), Store pipelines (8), native admission/recovery (1) and the delegated-routing CLI binary scenario (1). The original-driver scenario also passed as the entry baseline. Strict core cuts with/without routing, affected libraries, the CLI binary and default/minimal checks passed. Formatting covers all 27 scoped dirty Rust roots; Cargo.lock is unchanged and the scoped index is empty. See the latest TODO checkpoint for exact commands and limits.

**The previous empty-suffix rollback conflict does not reproduce.** The scenario now passes revised order/R2, empty selected suffix, rollback, replay and restart. Do not repeat a speculative fix or weaken guards.

The former harness-only `PreparedHarness::ordered_hooks` warning is resolved with a `service` feature gate. Host harness-only, service-only and combined strict cuts pass. Default and kernel-alloc dependency boundaries remain intact; host+harness has no normal Store/SQLite dependency. Missing native resources map to Unavailable with the existing conservative effect state.

Installed Rust/Cargo 1.95.0 was tested; repository pin 1.98.1 remains unqualified. Actual Store schema is 66, product version 0.15.0. This slice adds no Store migration.

## 3. Continue implementation in a coherent slice

First inspect the latest scoped diff, tests and jobs, preserving the completed resolver boundary and its passing scenarios. Do not repeat the former warning fix or empty-suffix rollback investigation.

Next define and implement one **remaining auxiliary exact-admission / older-closure custody boundary** through its original owner. Routing is qualified as recorded in the latest TODO checkpoint; do not repeat that slice. Summary/ContextFlow, side/title, planner and reviewer still use fixed host Hooks. Supporting selected behavior requires exact admission, original durable custody, current authority and private factual inspection. Overlapping old/new closures and continuation/state retirement need their own rules. Preserve the full HP-1–3 queue; choose one focused original-owner slice.

Use the existing owner, conditional capability, entered-mutation custody, Queue/admission mutex, CAS/replay and current-authority checks. A wire reference or user-supplied implementation is not a grant. Do not create another resolver registry, Agent, journal, dispatcher or execution ledger.

Keep self-MCP activation from waiting on its own active Turn. Preserve fixed host Hooks, original provider/tools/journal/history and exact unchanged component dependencies. Expensive preparation stays outside the short publication fence.

Older overlapping closures, auxiliary admission, continuation/state retirement, broader ContextProgram/Strategy and remaining typed component/facet contracts remain open. Sequential R1/R2 tests do not close the full HP-1–3 or V1–V7 gates.

## 4. Mandatory working constraints

- L5 only; no A1/X2 authoring and no new worktree.
- Never list/read/write/stage/reset/stash/commit or inspect staged entries under `.agents/plans/ux/**`.
- Preserve all unrelated work and staging. Scope Git inspection explicitly.
- Preserve physical Sandbox mount/config-v13 and release/0.17 freeze.
- Preserve the original Agent/TurnMachine/journals/Store/Input/Jobs/Process and authority owners.
- Current revocation remains authoritative; retained behavior does not retain permission.
- Preserve no_std/alloc and full/minimal/stateless feature cuts.
- Keep Rust simple, elegant, intuitive, composable and reusable; prefer clean high performance without speculative machinery.
- Use focused meaningful existing scenarios, not per-field fixtures or evidence archives.
- Root queue reconciliation belongs to its coordinator; do not silently mark DL-200 complete.
- Keep work to about 30 minutes, then checkpoint at a coherent boundary.
- Commit only when requested, with signing and exact expected-parent/owned-path checks. No push, tag, release, publish, deploy or destructive history change without explicit authorization.
- If using a temporary Git index, stage and write its tree in one connector call; do not assume it persists across calls.
- On bridge timeout, inspect current jobs/output/state before retrying. Do not cancel or ACK unrelated jobs.

At the end, report what changed, actual validation and toolchain, exact remaining gates, source/commit state and the next coherent action. Do not claim whole-workspace or foundation completion from selected tests.
