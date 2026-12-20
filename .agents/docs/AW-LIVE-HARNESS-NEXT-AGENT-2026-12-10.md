# AW — next-agent prompt, 20 December 2026

```text
Read AGENTS.md and .agents/docs/AW-LIVE-HARNESS-NEXT-AGENT-2026-12-10.md.
Continue on existing main. Prioritize authorized daily coding blockers.
The HP-6 shared local package check passed; see the foundations TODO for
limits. Preserve local edits and the daily build. No commits or pushes.
```

## Working context

```text
Work in /home/pvl/spaces/abird/src/aw. Current changes are uncommitted.
Using AW instead of Codex on our own work remains the first priority.

Read AGENTS.md, the opening of .agents/docs/CURRENT_HANDOFF.md and
.agents/plans/harness2-parity-2026-12-20/{TODO,README}.md.
See .agents/plans/harness-trial-foundations-2026-12-20/{TODO,PARITY}.md. Check live source; preserve all local edits
and untracked plans. Do not inspect or edit the reserved UX lane. For Git
checks append: -- . ':(exclude).agents/plans/ux' ':(exclude).agents/plans/ux/**'

A1 — Preserve target/aw-daily/aw. See .agents/docs/BROWSER-WORKSPACE.md
"Use AW for daily coding". The combined Chrome repair passed with a local
provider fixture on the rebuilt target/debug/aw after shared package work.
An earlier timeout before Steer remains unexplained. HTTP, attached native
and VS Code approval passed on the original A1 build. Repeat
python3 -B examples/sdk-client/test_web_approval.py --aw "$AW_BIN" --chrome
"$(command -v google-chrome)" on the newly built binary after shared changes.
A fixture is not adoption. Prioritize any blocker on an authorized real task
and follow-up; proceed offline while that awaits the user. No UX redesign.

A2 — The offline fixed-host example passed with default and durable-only
features. Keep cargo run -j 2 --offline --locked -p aw-cli --example
harness_trials working without an editor. See examples/harness_trials/
{main,worker,compare}.rs and .agents/docs/SDK.md "Compare two native
revisions without activating either". Reuse the public owners and original
keys. Recovery reads currently stop after inspection: no fresh allowance,
restored process-local State, rerun or activation.

B — Native offline H1–H5 passed. See .agents/docs/SDK.md "Run offline
invoice trials". Keep --harness2 optional. The cold resume demonstration
retains controller decisions in memory and does not restore a live task.
No generated code, quality or foreign package claim. H6 is independent.

Providers — Start with .agents/plans/provider-contracts-2026-12-20/{TODO,README}.md
and crates/aw-providers/README.md. Portable dialects, typed controls and
model/endpoint observations and opt-in local metering are in place.
Model policies flow from organization, user and connection to workspace,
project and Session. /models and /model-policy share the local HTTP contract.
Profile defaults and /compaction select live methods. Native menus can
include Compactors and Responses methods; standalone needs an owner journal.
Keep private windows with the live executor. Per-request overrides and
model-specific thinking budgets passed locally for memory-only Turns.
No permission for durable changes, automatic probing or secret inheritance.

Pi — Follow PARITY.md "Delivery order" and HP-6 AUTHORING.md. Start with
examples/sdk-host/src/process_review.rs and examples/process-extension-ts/
README.md "Run one installed review package". Both normal delivery and
--lose-reply passed: Tool, veto, View, typed State and Handler recovery.
--reload passed: review.2 adds locations; retained Tool selection, Handler
and incompatible State blocked publication. Read SDK.md "Reload a configured
live ABI 3 package" and "Fence a package shared by durable Actors".
tests/jobs_list/process_reload.rs covers native Defer, detached Bash, late
reservation and worker release. --withdraw passed: an attached Handler
blocked removal. After suspension, withdrawal and explicit reinstall with
a newer Tool epoch, the old binding failed. Fresh bindings read State at
sequence 1 and acknowledged the same pending receipt once. No replay.
See SDK.md "Withdraw a configured live ABI 3 package" and the foundations
TODO, "Pi host integration" and "Tests and verification".

HP-6 — ProcessOwners in src/actor_owner/process.rs retains all original
Services before admission. SessionStore::with_settled_agents checks them
in one immediate transaction, never across async describe. Both orders
passed in tests/jobs_list/process_reload.rs: either detached Bash Job,
late reservation or retained worker blocked publication without replay.
Keep the complete host-selected inventory. Never reconstruct a controller
or nest single-owner checks. Exact restart after loss stays separate.
No automatic discovery, remote maintenance, durable operation recovery,
packaging or foreign compatibility claim.

Change related in-tree APIs together; temporary breakage during a sweep is OK.
Maintain the usable build. Repair affected callers, tests and docs together;
run combined gates per sweep, not per helper. Recheck the affected coding path
when shared behavior changes. Record commands, results and gaps in the owning
TODO. Use plain Cargo in the root dev shell, normal target, one writer.

Keep authority, CAS/writer fences, intent before effects, v54 delivery, paid
results, unknown/no-replay, disclosure and isolation intact. No new grants,
schema/protocol changes, §10.4 continuation, 017 mount/config-v13, credentials,
live providers, spend, generated code, activation, downstream edits, subagents,
branches/worktrees, commits, pushes, publication or deployment without separate
authorization. Keep blocked profiles open; continue unblocked work. Do not
rearm the general loop. For long jobs use a terminal wake and 20-minute
progress checks. Inspect actual output and exit status.
```
