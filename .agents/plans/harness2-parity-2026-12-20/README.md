# AW — Harness² parity as an optional application

Author: OpenAI (planning assistant)
Owner: @pvl

[Live work and checks](TODO.md) · [Foundation prerequisite](../harness-trial-foundations-2026-12-20/TODO.md) · [Research and source map](../../docs/notes/harness2.md)

## Target and boundaries

Reproduce [Harness²](https://github.com/google-research/harness2/tree/6868817518876de8fd170c6a8354daca273b6191)
as a consumer of AW's public APIs. Match the [algorithm](https://arxiv.org/abs/2610.14224v1),
editable capabilities and experiment workflow; distinguish those from
matching a score. No import of upstream runtime policy or benchmark
dependencies into AW's core.

**Batch B** extends the [A2 trial example](../harness-trial-foundations-2026-12-20/README.md#f1--run-two-exact-revisions).
The [A1 coding path](../harness-trial-foundations-2026-12-20/README.md#a1--replace-codex-for-daily-coding)
is already the primary product. Keep it runnable while UX evolves independently.
Return coding regressions to the shared owner before expanding the experiment.
Build H1–H5 as one application change. Keep the fixed-host comparison runnable
without an editor. H2 provides a useful intermediate run; do not fork a second
implementation for H3. Move shared fixes to the original owner, migrate affected
callers together, and do the integration sweep once the full path is in place.

Start with a trusted Rust application. The application owns roles, prompts,
search, editable choices, selection, reflection and stopping. Agents return
data. An authorized caller may later propose the same changes through
programmable APIs without acquiring evaluator, installer or activation rights.
Keep the fixed-host path working with **no self-editing grant**. Never make
this a built-in Agent role, a new LoopStrategy or a default background task.

Three independent decisions:

1. **Deliver** one existing result on this task.
2. **Learn** a scoped procedure for future proposals, or retain nothing.
3. **Activate** a future binding only via independently authorized validation.
   The first two decisions never imply the third.

## H1 — Execute one contrastive step

Extend the foundation consumer, not its shared owners. Use deterministic
local editors and a local executor first. Run the real candidate and
execution path. An example that ranks canned answers does not qualify.

| Stage | Receives | Produces |
|---|---|---|
| Reference | Common base, task, approved source snapshot | Actual behavior and deliverable |
| Two independent proposals | Same reference, starting definition, permitted prior lessons | One general procedure edit and one domain edit, each with a reason |
| Two probes | Separate prepared candidates and equivalent fresh starts | Observations and deliverables under exact revisions |
| Composition | Diffs, decisions and permitted evidence from all three runs | A revision that may retain, combine, revise or reject changes |
| Final | Fresh start with the composed harness | New execution, not a synthesis of prior answers |

Validate every proposal against a finite allowlist, exact dependencies,
limits and a semantic diff. One corrective attempt may use the validation
error; charge it. If still invalid, keep the starting configuration and
label the fallback. Never turn failed or uncertain execution into an
implicit retry. No hidden answer or score in any editing stage.

Use task A: reconcile a duplicate invoice line. One edit introduces a
total check; one groups by invoice **and** line. Let observed behavior
decide what survives. At K=1 deliver only the executed final, no selector.
The workflow produces a draft, not authority to publish or act externally.

## H2 — Close the second loop

After adoption, a separate reflection pass sees the task-local contrasts
and decisions. Require an applicable cue, a lesson, supporting observations
and an exact reusable revision or component reference. Permit no entry.
Selection alone is not proof of improvement.

- Scope the index by authorized owner/audience and task domain, with the
  experiment configuration and stream order explicit. Freeze the library
  at each task's start. Only earlier eligible entries are visible. Different
  domains can progress independently under the same overall budget.
- Reuse compatible scoped State for small indexes where appropriate.
  Reference existing authorized artifacts, not copied transcripts. Bound
  retrieval and retention; recheck current access and availability at use.
  Losing the reflection reply must not append a duplicate or rerun a task.
- Task B uses different source facts. Start its executor from the **same
  common base**, not A's selected revision. Editors may reuse a procedure
  but not A's private content or grants. Run the same case with the library
  disabled to isolate reuse. This two-task result demonstrates mechanics,
  not generalization.

## H3 — Match width, depth and blind selection

Use the same step and budget accounting, not separate engines.

| Per task | Parallel K | Sequential K |
|---|---|---|
| Initial pool | K base runs | K base runs |
| Proposals and probes | K general + K domain from the base | One of each per round against the current revision |
| Composition | K independent compositions see the shared pool | Carry each executed composition and permitted history to the next round |
| Selection | K executed finals only | All K executed round finals, not just the last |

For K > 1, give a selector only the task, approved sources and anonymized
deliverables. It must choose an existing final. No base, raw probes,
harness identities, judge data or new output. Preserve empty-pool failure
and mark a selector fallback as unsuccessful; never learn from it.

Check the [upstream ledger](https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/core/ledger.py#L15-L34):
4K logical executor runs and 3K editor sessions per complete task/mode.
Report selection, reflection, retries, grading, cache reuse, actual attempts
and spend separately. K is neither concurrency nor an allowance multiplier.
Use K=2 to exercise both shapes. Resume by original decision and operation
identity. A missing or changed input invalidates reuse; it does not authorize
another effect. No silent substitution of the current model or harness.

## H4 — Cover the eight editable surfaces

Start the needed subset during H1–H2. Finish the catalog here. For each,
demonstrate a behavioral change under unchanged authority, not merely
serialization. Use the [AW mapping](../../docs/notes/harness2.md#the-eight-editable-components).

| Surface | Consumer behavior | Authority boundary |
|---|---|---|
| C1 Instructions | Compose bounded clauses and observe the admitted prompt contribution | Host prefix and accepted history stay fixed |
| C2 Guardrails | Select a procedural rule or an approved veto | Cannot relax policy or override a refusal |
| C3 Memory | Select approved context for this worker | Separate from the editor's library and production State |
| C4 Tool guidance | Change advice or narrow visibility | Do not alter schema, effect, grants or site by prose |
| C5 Subagents | Select a bounded specialized child and use its result | Original delegation and spending owners; no ambient grants |
| C6 Skills | Advertise a trigger and load the pinned body only on demand | Eager `append_skill` alone is not lazy loading |
| C7 Scripts | Select a deterministic helper and verify its output | Existing Tool/Process admission, isolated input and output |
| C8 Plugins | Select a versioned Hook or extension and observe a veto or projection | Installation, live grant, callback disclosure and activation are distinct |

Validate dependencies, stable component IDs, skill triggers, helper
availability, compatibility and size before execution. A skill is not
permission to run an adjacent script. Offer explicit support profiles:
a vetted catalog is useful but **does not count as generated-code parity**.
The latter requires H6's separate qualification.

### Reuse the extension path

- For C2/C4/C8, exercise a pinned veto or visibility change through the
  existing registry. For the Process profile, reuse the [Agent offer](../../../examples/process-extension-ts/agent.mts)
  and [real host binding](../../../crates/aw-extensions/tests/agent_members.rs).
  A filtered Tool is not a revoked grant. A result veto cannot undo a call.
  Keep Process/Node opt-in; the native path needs neither. Only credit the
  profile actually exercised. Do not implement general reload or Pi RPC.
- For C3/C5, use the original State and delegation owners. One child's
  result may enter a proposal under current disclosure; its grants and
  remaining budget do not transfer. Distinguish worker memory, reusable
  lessons and the authority to access a source again.
- For C6/C7, advertise name, cue and exact installed revision without the
  body. On a match, resolve that pinned resource under current access and
  charge the admitted bytes. On a miss, load nothing. Withdrawal or changed
  identity must not substitute the latest body. Adjacent executable helpers
  need independent Tool grants. This is [Pi-like behavior](../harness-trial-foundations-2026-12-20/PARITY.md#pi-replace-the-old-estimate-with-profile-level-evidence),
  not foreign package support.

## H5 — Reproducible tasks and independent comparison

- Keep the task adapter small: task/source materialization, deliverable
  discovery, permitted trajectory rendering and separate scoring. Support
  domain order, seed, subsets, dry-run cost/selection preview, resume,
  baseline judging and reports. A seed is not proof of model determinism.
- Start with local task adapters. For the external benchmark track cover
  JobBench, LAB and WorkBuddy Code/Web/Office. Keep third-party environments,
  dataset terms, rubric files, rendering and judges outside the worker and
  shipped core. Label differences from upstream, including component support,
  budgets and grading. Use AW as executor; isolate any OpenCode/Codex
  reference comparisons as external adapters, never privileged fallbacks.
- Compare unchanged base, matched-cost repeated-base selection, K=1 with
  and without experience, then both recursion modes. Hold the model,
  inputs, grants, source start, Tool versions and network rules fixed.
  Use chronological held-out streams and compare equal budgets. Record
  coverage, regressions, cost per usable result, latency, errors and unknown
  usage; distinguish a valid zero from a missing judgment.
- Separate **ungraded exploration** from **independent validation**.
  Use fresh paired members for supported text cases. Do not coerce rich
  deliverables into the current text evaluator. Admit any paid or multimodal
  judge separately. A result used to edit a candidate is not held-out proof.

## H6 — Full executable and external qualification

Separate gates, not prerequisites for the offline controller. Keep any
unmet claim open. No permission to use credentials, run external models,
download datasets, run generated code or change containment is implied.

- **Generated helpers and middleware:** demonstrate new behavior not present
  in the fixed catalog only with an approved isolated execution profile.
  Enforce independently controlled runtime, read-only inputs, bounded output,
  resource limits, denied ambient access, stop and proven cleanup. Reject
  unsupported environments before launch. Neither syntax checking nor the
  [Linux read-only ABI 3 example](../../docs/SDK.md#run-an-abi-3-extension-in-a-linux-sandbox)
  alone qualifies arbitrary generated programs. Never load them into the host.
- **Model and benchmark runs:** require explicit model, scope, cost ceiling,
  data rights and network constraints. Start with a bounded real task,
  then qualify each authorized adapter. Keep rubrics inaccessible to workers
  and editors. Report actual splits, models, execution limits and deviations;
  do not claim the paper's gains from deterministic tests or different runs.
  Do not reproduce upstream unrestricted network or disabled-sandbox defaults.

## After parity, not prerequisites

Only with measured value: adaptive effort, abstention or baseline retention
in a separate product mode, counterexamples and expiring lessons. Keep the
reference algorithm reproducible. Follow [HP-7/8](../live-programmable-harness-2026-11-28/LEARNING_AND_DELIVERY.md)
for sealed comparisons and any evidence-bound promotion. The current
instruction-only policy check is advisory. Recheck fresh authority, exact
baseline, report, policy and candidate at the existing next-Turn binding
CAS. Rollback selects a compatible future revision; it never undoes effects.
No unattended promotion or wider harness work is activated by this plan.
