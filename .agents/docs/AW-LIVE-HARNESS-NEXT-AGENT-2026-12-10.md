# AW — next-agent prompt, 19 December 2026

```text
DL-200 R6 on L5 in /home/pvl/spaces/abird/src/aw, existing main.
The approved local scope is complete. Wait for a new assignment.
Read AGENTS.md, the opening of .agents/docs/CURRENT_HANDOFF.md, and
.agents/plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md. Use the
relevant sealed SPEC/IMPLEMENTATION sections and master §10.3 as needed.

43/43 checked. See the live checklist for post-qualification cleanup.
Linux Rust workspace, ABI 3 Sandbox discovery, Action and restart, and
native/portable x86_64 Nix owner-copy checks passed. The corrected
dotlink consumer passed against its original pin and this AW checkout.
Preserve its local changes. No further downstream edits or repin without
separate approval.
Do not repeat unchanged green gates.

Retain live v54 delivery, replay and disclosure paths.
Checkpoint retirement stays source-Agent Manage only; the optional Project
grant is deferred. The offline process-layout-release command needs explicit
--agent-confirm-quiescent for an armed or legacy claim. Operator confirmation
is not backend proof. Automatic armed recovery is a separate launcher gate.
Keep the wider harness, §10.4 and 017 mount/config-v13 out of scope.

Do not rearm the general continuation loop; the user cleared it. Use a
terminal wake and 20-minute progress check for long jobs. Inspect actual
outputs before checking off work.

Do not inspect the reserved UX lane. No subagents unless explicitly requested.
No new branches/worktrees, grants, schema changes, commits, pushes, publication,
deployment or live providers without separate authorization. Reuse fixtures and
shared Rust primitives; keep simple, efficient paths and avoid per-helper
evidence, speculative optimization or new harnesses.
```
