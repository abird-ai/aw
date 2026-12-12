# AW — next-agent starting prompt, 10 December 2026 (published Workspace checkpoint)

Copy this into the successor conversation. Main handoff and history companion remain authoritative.

```text
Take over **p/abird/aw** in:

/home/pvl/spaces/abird/src/aw

**Use dotlink---l5 as the ONLY source-authoring connector.** Existing main checkout only. A1/X2 execution/testing only when explicitly authorized. Preserve all newer dirty/untracked work and other agents' staging. No new branch/worktree, reset/clean/stash, commit, push, host/network/credential change, deployment or spending without separate explicit authorization. Never list/read/write/stage or inspect reserved .agents/plans/ux/ or its staging. Explicitly exclude it in status/diff. Root queue belongs to coordinator.

### Establish complete context first

Read in order:
1. AGENTS.md, .agents/plans/README.md, then only the active Workspace views and DL-200 ownership rows in .agents/plans/TODO.md.
2. .agents/docs/CURRENT_HANDOFF.md — current owner-priority introduction; historical remainder is reference.
3. .agents/docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-10.md — read all §§0–11, including new §§6.9–6.13, §8–10 and active §10.2.1.
4. .agents/docs/AW-HISTORY-THROUGH-2026-12-10.md — original design/chronology, all 143 retained original records, complete 924-commit ledger, refreshed section maps and exact remaining-work indexes. Follow the original specs and historical references relevant to each owner, not superseded next instructions.
5. .agents/plans/workspace-views/README.md, TODO.md, REMOTE-DEVICE-TRUST.md (all §§1–19), NEXT-AGENT.md; .agents/docs/BROWSER-WORKSPACE.md and AWNET.md. Read Workspace DELEGATED-BROWSER-AUTHORITY.md, NATIVE-PTY-CUSTODY.md, LIVE-PTY-MIGRATION.md and ADOPTED-CHILD-LIFECYCLE.md before relevant custody work.
6. Read the actual source/fixtures named in master §10.2.1. DL-200 SPEC/README/TODO and live harness DESIGN/FOUNDATIONS/API_AND_PROTOCOLS/IMPLEMENTATION/AUTHORING/CODEX_PARITY/TODO are indexed in the companion; read relevant sections before advancing those lanes.

### Current verified state

Published main = origin/main = live upstream at 47f2c24b5dbf484d6715f78578a0baaf87542f2d (or legitimate descendant). Five signed groups: 9e1c85e backend; 9f51752 native; 56db9cf browser; 5627f2a real consumer fixture; 47f2c24 documentation/priority reconciliation. This refreshed handoff is documentation-only on L5, not separately committed/pushed. Revalidate HEAD, remote and scoped status/diff; never reset to this hash. Actual Store schema 77, v0.15.0; inherited AGENTS.md schema-33 prose stale, no migration authorized.

Owner priority: Shared Toolset 36/36 scoped complete; shared runtime 128/135, all 128 nondeferred complete, Windows/macOS deferred and generic Sandbox/config-v13 frozen; Workspace views 232/240 active; DL-200 37/43 follows; live harness 578/627 paused (Codex 32/35 scoped checklist, Pi ~56% workstream estimate). These are checklist counts, not release/whole-product parity. Do not close broader gates prematurely or duplicate HP-6/DL-200 owners.

### Continue the next implementation

Start **offline/stale/expiry presentation, master §10.2.1**. Do not redo qualified Workspace §§12–19: protected two-node reads, immediate rendezvous rematch/resident denial, exact persisted grant lifecycle, native/browser Files/Git/immutable Review and committed remote Agent documents passed real fixtures. Agent-only permission and exact branch ACL distinct; member withdrawal Store-qualified, transport positive case original author after writer handoff, not a separate distinct-member or running transcript qualification. Current native Files/Git errors retire affected scopes conservatively.

Reuse existing typed error/read/lifetime contracts: distinguish transient unavailable, known expiry, actual denial and changed source/scope. Hide unauthorized/unverifiable content and derived state, retain inert exact binding for permitted recovery, preserve independent Local/pinned views and original draft/caret/live shell. Bound pending/refresh and reject late completions. Explicit new selection/grant for replaced/revoked authority, no Local fallback, implicit execution or effect replay. Qualify using existing real two-AwNode HTTP/native/Chrome fixture, not another test framework. Then post-ACK partition and remote/distinct-Actor/broker crash/reboot PTY custody with original transaction/fences, no ownership manufactured by timeout. Platform and other-owner visual gates separate. After selected Workspace completion advance DL-200 §10.3 (source/Sandbox/Vault, traversal/disclosure, registry/dynamic Process and compatibility). Wider harness later; paused required-question recovery in §10.4.

Engineering contract: clean, simple, robust, intuitive, scalable, elegant, composable reusable Rust primitives; maximize shared-library reuse, zero-cost where clean, targeted hot-path performance without convoluted maintenance. Avoid over-engineered tests/checks/evidence. Application roles/policies outside core. One original Agent/runtime/owner, Runtime/Actor/Message/Envelope, Hook Next/Defer, exact authority and journal. Never bypass owner.lock or replay uncertain effects. Use plain Cargo locked/offline, AW_BASH/AW_GIT, bounded jobs and real qualification; private disposable loopback only. Aim for coherent checkpoint within ~30 minutes. Record actual results, decisions, limitations and exact paths in owning plans; no commit/push without fresh explicit request.
```
