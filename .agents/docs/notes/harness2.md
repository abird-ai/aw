# Harness² and AW: improve the harness without changing the runtime

**Recommendation:** build the first contrastive improvement workflow as an
opt-in consumer of AW. Do it early enough to test the API, before designing
a general optimizer. Do not redesign the Agent, add a second scheduler, or
make every Turn pay for learning. **Selecting today's answer, retaining a
lesson and changing tomorrow's active harness are three separate decisions.**

Scope: source review of [Harness² at 6868817][repo], [Xu et al. v1][paper]
and AW at `3dd34985` with the local routing cleanup. This is a design
comparison, not a performance result. For the [current work order][handoff],
see [trial foundations](../../plans/harness-trial-foundations-2026-12-20/TODO.md) →
[Harness² parity](../../plans/harness2-parity-2026-12-20/TODO.md).

## What actually recurses

A harness is the instructions, tools, procedures and control around a model.
Harness² keeps weights fixed. The **execution harness** varies within a task.
The **improvement harness** is the process that edits it; in this release
what changes across tasks is its **library**, not its stage code, prompts,
permissions or model weights. The execution harness starts from the common
base again for the next task. It does not become the last winner by default.

### One task, with no answer key

1. **Reference.** Run the original harness on the real task. Observe what
   the executor actually did and what it delivered. A baseline is evidence
   of behavior, not a correct answer.
2. **Propose.** Two separately scoped editors see the task, harness, prior
   experience and reference evidence. One fixes a transferable failure
   (e.g. never verifying outputs); the other fixes a domain failure (e.g.
   aggregating payments at the wrong grain). They propose *runnable
   configurations*, not just competing answers.
3. **Probe.** Execute both on the same input, matched model and environment,
   from independent mutable starts. Compare concrete effects and regressions.
   Seeing a better result once is not causal proof.
4. **Compose.** Inspect changes, reasons, actions, errors and outputs. Keep,
   discard, revise or combine edits, including keeping the original harness.
   **Run the composed harness again.** A merged plan that has not run is
   not the deliverable.
5. **Select.** At `k=1` deliver the one final, with no ranking call. At
   larger budgets a selector compares anonymized **final deliverables**
   against the task and sources, not their authors or harnesses. It picks
   an existing artifact, not a new synthesis. Base and proposal runs are
   excluded, even in sequential mode. If no final delivers, selection fails;
   a selector error can record the first surviving final as a fallback
   without marking the selection successful or teaching from it.
6. **Reflect after adoption.** A separate pass sees the improvement record,
   including the decisions and chosen result. It can decline to offer a
   lesson. The release checks for nonempty **cue, lesson, evidence** before
   adding an entry with the adopted tree and notes. This is a structure
   check, not independent verification that the lesson is true.

Sources: [paper §§2.2–2.3][paper], [recursion][recursion], [selection][selection],
[reflection][reflection], [library][library], [scheduler][schedule].

### Width, depth and real cost

| Per task, one mode | Parallel | Sequential |
|---|---|---|
| Reference | K base executions | K base executions |
| Search | K general + K domain edits against the base | Two edits against the current revision per round |
| Composition | K independent compositions from one shared pool | One per round, carrying the previous composition and accumulated evidence |
| Selection pool | K executed compositions | All K executed round finals, not just the last |
| Across tasks | Earlier entries in the same domain only | Same, with a separate library |

The [ledger][ledger] counts **4K executor runs + 3K editor sessions**.
Selection, reflection, retries and benchmark judging are outside that identity.
A normal successful learning task at K=1 therefore has **8 logical sessions**
(4 + 3 + reflection); K=5 has **37** (20 + 15 + selection + reflection).
These are neither API-call counts nor a price multiplier: a session may
take many model turns, call tools, retry or reuse cached work. Parallelism
reduces waiting, not total work. K controls logical width/depth, not the
number of simultaneously authorized workers.

The [experiment guide][experiments] orders tasks within a domain; different
domains can run concurrently. Libraries are separated by benchmark,
executor, mode, budget and seed. The task order seed is not a model sampling
seed. Task and harness [fingerprints][runmark] guard result reuse where
available; [tests][inputtests] retain compatibility with missing input
identities. This is benchmark resume, not proof that repeating a real
external action is safe.

### Details that matter for implementation

- The [adapter contract][adapter] separates task inputs, execution,
  trajectory, deliverables, validation and grading. A run view carries
  status, cost and location, not its score. The editor receives an
  [evidence directory][evidence] to inspect on demand. Individual observations
  may be clipped. WorkBuddy Code exposes deliverable names rather than
  contents to the proposer. The selector gets a different projection.
- [Tree validation][tree] restricts file shapes, always-on size, skill and
  worker metadata, helper references, and applicable Python/hook syntax.
  The editor can get a corrective attempt; failure can yield the previous
  tree with a recorded fallback. A fallback is not a novel successful edit.
  Valid syntax is not safe execution.
- [OpenCode][oc] composes four always-on files; [Codex][cx] uses
  `AGENTS.md` and lifecycle hooks instead of TypeScript plugins. Support
  varies by benchmark: [LAB][lab] disallows subagents; [JobBench][jb] and
  [WorkBuddy][wb] allow them only on OpenCode. Eight conceptual components
  do not imply eight equally supported switches everywhere.
- The release offers a [deterministic demo][demo], separate run/judge/report
  commands, baseline judging and multiple benchmark adapters. The [public
  release][access] does **not** restrict executor network access and reports a Codex
  validation run retrieving a public rubric. Its Codex sandbox is disabled.
  That is a reason to isolate evaluation, not a finding about every paper run.
  Path and verdict filters cannot substitute for isolation.

## What the evidence supports

The [paper][paper] reports means across three shuffled streams; two fixed
executor models (Gemini 3.5 Flash, GLM-5) × OpenCode/Codex. The default
editor/selector was Claude Opus 4.8 under OpenCode. These are the authors'
results, not reproduced on AW. The ranges below are differences in reported
means across the four configurations, **not** confidence intervals.

| Benchmark and test set (Appendix B) | Metric | K=1 vs base | Parallel K=5 additional vs K=1 |
|---|---|---:|---:|
| WorkBuddy, 40 Code / 35 Web / 25 Office | Macro-average of three domain scores | +3.0 to +11.5 | +2.9 to +3.9 |
| JobBench, 34 professional tasks | Weighted rubric score | +1.2 to +4.5 | +3.0 to +4.2 |
| LAB, 100 legal tasks | Criteria passed, not fully solved tasks | +2.0 to +11.8 pp | +2.6 to +6.7 pp |

**What to prioritize** (Tables 1–3, 6–7; Figures 5, 7–8, 14):

- At K=1, Gemini/OpenCode, removing the library cost 3.1 / 1.8 points on
  WorkBuddy / JobBench; replacing scoped editors with generic ones cost
  2.9 / 3.7; skipping composition cost 1.6 / 1.9. Do not reduce this to
  best-of-N sampling or a memory search box.
- On WorkBuddy, Gemini/OpenCode, K=5, removing skills from an already
  improved harness cost **5.3** points on average, scripts **3.7**, grouped
  prompt changes **1.5**. Not additive; no reoptimization after removal.
  Prioritize skills and *approved* helpers before generated plugins.
- Direct editing without runs or library dropped Code from 73.4 to 63.2.
  In a separate K=2 study the same model could edit and execute. Separate
  responsibilities matter more than requiring a different model vendor.
- Parallel finished ahead of sequential at K=5 in the Code/Office study,
  not at every budget. JobBench tool error rate fell from 14.4% to 9.1%
  while calls rose from 27.4 to 32.8 for Gemini/OpenCode at K=1. Executor
  step counts do not include the entire improvement process.
- Regressions include a selector picking 55 over 95 and multiple candidates
  sharing a false assumption. Retrospective leave-one-out reuse can see
  later tasks; it is not online evidence. Even a successful local adaptation
  needs a separate test for transfer. Running the [default datasets][bench]
  is not reproducing the paper's exact splits, models or network conditions.

## AW comparison: what exists versus what must be built

**Without privileged self-programming:** a fixed, trusted Rust host can run
ordinary Agents, collect permitted evidence, ask ordinary editors for data,
validate it and construct fresh, private executors. Give the model no
preparation, installation, State-write or activation authority. Use
[AgentBuilder and Agent events][agent] with preinstalled capabilities, or
let the host alone use [versioned candidates][candidates] and keyed child
creation. No live reconfiguration or model training is required.

**With optional authoring:** authorized clients or Agents can propose
revisions via the same preparation path. The host resolves exact installed
implementations; readiness, grants, execution and activation remain distinct.
With *neither* variable configuration *nor* component selection, rerunning
a fixed Agent is sampling, not harness improvement. A closed catalog
supports the method but not arbitrary new executable capabilities.

### The eight editable components

| Harness² lever | Existing AW mechanism | What the optional consumer adds |
|---|---|---|
| C1 System prompt | [Instructions][definition] and native [InstructionProgram][instructions] prefixes | Propose ordered, bounded clauses. Do not replace the host's immutable input or accepted history. |
| C2 Guardrails | Instructions for guidance; [Hooks][hooks] for vetoes; [Envelope][envelope] and ToolPolicy for enforcement | Trial a checklist or a preapproved restriction. Editable text cannot relax grants, undo effects or set the judge. |
| C3 Memory | [ContextProgram][context] selects authorized pending attachments; [Agent State][state] supports scoped CAS | Keep a separate domain library of reusable procedures. Feed selected entries to editors, not every worker's permanent context. |
| C4 Tool guidance | Instructions, scoped Tool metadata, tool-name ceiling and registered Toolset | Experiment with usage advice and narrowing. Changing the actual schema, effect or implementation requires its owner's registration. |
| C5 Subagents | [Private children and delegated allocations][children], exact revision selection, Jobs and original spending authority | Define worker roles in the consumer. Give each its own initial state and explicit limits; a proposed role creates no grant. |
| C6 Skills | [Explicit instruction skills][skills], [registered append_skill][changes] copies text at preparation | First select approved text. Later expose a small catalog and a bounded read Tool for requested bodies with revision/source checks. Eager append is not lazy invocation. |
| C7 Scripts | [Instruction bundles][bundle] contain no code. Native Tools, Actions and authorized [Process Jobs][process] can run helpers. | Select vetted helpers first. Generated code is an inert candidate until separately approved or confined by a qualified execution profile. |
| C8 Plugins | Versioned native Hooks, Tools, Actions, Views and [opt-in ABI 3 members][abi] | Select existing middleware or express a bounded rule. ABI 3 gates get constrained projections, not arbitrary access to arguments and result bodies. No automatic loading from model output. |

AW can also vary context selection, approved routing and tool concurrency.
Keep those fixed during an initial comparison. The [stock child profile][childprofile]
uses fixed installed components and rejects arbitrary executable settings;
a richer native host is not a promise about the CLI or MCP. The current
[LoopStrategy][loop] schedules tool parallelism in the original loop. Do
not replace it with an optimizer. [Controller Actions and workflows][strategy]
are optional host choices, not a new execution engine.

### The gaps are between runs

| Capability | Available now | Missing for full parity or production use |
|---|---|---|
| Prepare, inspect, compare edits | Private revision, fork, semantic diff, exact resolution, binding for an admitted Turn | Consumer-owned editable subset, validation feedback, candidate ancestry and reasons for composition. A portable receipt does not install code. |
| Matched probes | Fresh Agents, separate State publishers, [checkpoint restore][restore] for supported history/source sets | Host must supply the same immutable start and separate writable roots. A history fork is not a filesystem clone; shared roots can serialize Turns. No automatic clone of remote services or side effects. |
| Behavioral evidence | Native Tool events/receipts, [exact public result][turn], timeline references and [retained Job output][output] | A bounded authorized view of differences and deliverables, distinct for editor, selector and judge. Public Turn lookup is not a durable trajectory export. |
| Orchestration and resume | Keyed create/send, original Queue/Turn, operation lookup, cancellation, [handoff recipes][handoffrecipe] | Controller stores the decision, stage and original keys before submission. Recover original facts, not a second status ledger. Missing or uncertain dispatch is not a retry signal. |
| Cross-task reuse | Candidate refs, private State and context references | Scoped, ordered index, applicability, contrary evidence, expiration and withdrawal. Agent State is bounded (64 KiB JSON per value), not a shared artifact store or Vault. |
| Independent evaluation | Native [paired admission][paired], [membership][membership], [settled reads][settled], [provisional reports][report] | No installed end-to-end experiment service from the [method catalog][catalog] alone. Isolation, case release, ordering and aggregate reservation are host responsibilities. |
| Durable promotion | [Next-Turn activation][activate] checks the expected binding. [PromotionRequirement][promote] can assess a supplied sealed report and diff. | No production report sealer or evidence field on the current activation request. The policy result is advisory. No unattended promotion from a score. |

**The key mismatch:** [ExperimentSpec and ImprovementSpec][spec] describe
a paired baseline/candidate comparison and an instruction-only improvement
profile. The [native evaluator][evaluator] takes released case and answer
text (64 KiB each) and can abstain. The paired projection covers at most
256 requested slots; it does not schedule work. This is valuable for
*validation*, not an API for an ungraded population of probes. Do not
relabel one base receipt as several independent trials, turn a model's
preference into a score, or require a gold label for exploration. Use new
paired runs on independent cases when making a transfer claim. Keep paid
or multimodal judging a separately admitted operation.

The [limits][limits] also differ: the paper describes up to 200 model turns
per rollout; the current AW harness limit is at most 32 model rounds per
Turn. A session and a Turn are not equivalent. Longer work needs explicitly
budgeted progression, not an invisible limit increase. Track total elapsed
time, model attempts, known tokens/cost, missing usage, children, Tool calls,
output bytes and cancellation across **editors, executors and judges**. Do
not multiply an allowance by K or infer a monetary cap from `HarnessLimits`.

### How an AW run would fit together

1. **Author:** start with `harnesses().get` / `fork`, accept only permitted
   changes, call `prepare` and inspect `diff`. A trusted host can use
   `prepare_native` against a frozen inventory. Reject changes to grants,
   evaluator, credentials, payer or policy. A diff is not an approval.
2. **Execute:** use separate keyed `agents.create` / `agents.send` operations
   for the reference, probes and final. Keep the original parent, operation
   keys and stage-to-revision mapping. Check the admitted harness on the
   *actual Turn*, not just the requested revision or current Agent binding.
   If the parent owns the same tool root, do not wait inside its Turn for a
   child that cannot start; coordinate from the host after release.
3. **Observe:** build the editor view from explicitly released inputs,
   relevant Tool status/error and bounded output, final artifact references
   and omissions. The selector sees only task, sources and blinded results;
   the independent evaluator alone sees protected labels. Do not reuse a
   single transcript for all three roles.
4. **Validate separately:** for an independent comparison use
   [`submit_trial` → `trial_members` → `settled_member` → `provisional_report`][recipe].
   Admission records membership alongside the original Queue write. An
   ordinary exploratory send cannot be enrolled after the fact. Missing
   usage, missing outcomes and valid zero scores remain distinct.

## What to build, where and when

| Layer | Decision |
|---|---|
| Kernel / Agent | **Keep.** One TurnMachine, grant checks, journal intent before effects, immutable receipts and explicit unknowns. No optimizer, benchmark schema, prompt roles or library on the normal Turn path. |
| Existing host / Store owners | **Reuse first.** If a consumer cannot get authorized evidence, enforce a shared reservation, or bind a report to activation, fix that exact owner. Persist only facts required for safe resumption or a commit decision. |
| Optional trusted application or native Action | **Build here first.** Own the Propose–Probe–Compose policy, editor prompts, admissible edits, search width/depth, selection, reflection, retrieval and stop rules. A Rust consumer needs no new extension ABI. Offer a narrower remote interface only when a real client needs it. |
| Adapters and extensions | Implement task materialization, skill retrieval, helper tools, artifact rendering, domain checks and benchmark-specific judges. The trusted host controls what data and effects each receives. |

### First authorized slice: two tasks, one step each

Do this **before** a general learning service, when harness work resumes.
It does not require automatic promotion. The existing [learning design][design]
puts the controller outside the runtime; pull forward the **example**, not
all of HP-8. Start from the [existing offline fixture][fixture]
and [sibling workflow][handoffrecipe], not a new framework.

1. Use two small reconciliation tasks with different source facts. Fix the
   executor, tool grants and start snapshot. Offer only instruction edits,
   one approved reconciliation skill and a read-only verifier. No network,
   live writes, generated code, production State or activation grant.
2. On task A, demonstrate a base that misses a duplicate row. The general
   editor proposes checking totals; the domain editor proposes grouping by
   invoice **and** line. Probe independently, then execute the composition.
   Show a reviewer the diff, the specific observation that motivated each
   retained change, the final output and the full cost. Simulated executors
   verify mechanics only, not quality.
3. Retain an optional lesson with its applicability, evidence references and
   exact component revisions. Task B starts from the same base. Its editors
   may adapt the procedure, never import A's invoice data or authority.
   A different audience or withdrawn source must not receive the lesson.
4. Stop after B. Verify that the parent binding and production state did
   not change, no unapproved effect occurred, and a lost reply can be
   inspected without another execution. No global scheduler, schema change
   or background learning. If existing interfaces suffice, stop changing AW.

### Next, only with evidence of value

- **Exploration:** add width/depth and blind selection in the same consumer.
  Keep an exact finals-only research mode. For product use allow abstention,
  baseline retention or human review. A draft or proposed patch can win;
  sending a message, publishing a change or touching production is a new
  authorized action, never performed once per probe. For non-repeatable
  tasks probe simulations/read-only drafts or decline.
- **HP-7 validation:** compare against the unchanged base **and** a
  matched-cost repeated-base selector. Hold inputs, grants, executor, model,
  tool versions and network policy constant. Compare one step with/without
  prior lessons on an ordered held-out stream. Track regression severity,
  coverage, errors, cost per accepted result and latency. Freeze the library
  during each task; keep graders and labels outside the editable environment.
  If needed, add a reusable host projection of released Tool outcomes,
  artifact references, provenance and explicit gaps. Never pass private
  reasoning, raw journals, credentials or unrestricted history to editors.
- **HP-8 promotion:** only after [independent comparable reports][learning].
  Require adequate coverage, no disallowed regressions, cost bounds and
  current authority. Check the exact base, candidate, evaluator, policy,
  case set and report at the existing binding commit. A stale baseline
  invalidates the decision. Rollback selects a prior compatible revision
  for future Turns, not a reversal of old effects. Broaden beyond
  instructions only under a separately reviewed policy.
- **Executable evolution last:** an optional [Linux ABI 3 profile][linux]
  runs an explicitly prepared read-only package without networking. It
  does not qualify arbitrary generated code with writable inputs or prove
  descendant cleanup. Require a separately qualified boundary for that
  capability. No implicit conversion of a lesson into a grant.

This goes beyond the released algorithm in **control**, not proven quality:
adapt effort to remaining budget, retain counterexamples, expire stale
lessons, compare transfer independently and explain or undo future selection.
Reconsider the core only if a concrete consumer cannot preserve an invariant
through the existing Agent, admission, observation or settlement owner.

## Verification and limits

- Read the original paper including methods, ablations, failure analysis
  and appendices; checked the public code, adapter differences and tests.
  No upstream code, live model, paid judge or benchmark suite was run.
- AW: `cargo test -j 2 --offline --locked -p aw-cli --test host_control state_coexistence::paired::`
  passed **5/5** using the existing offline fixtures. Covers bounded partial
  scoring, edited input refusal, original membership after reply loss,
  uncertain effect preservation and exact cancellation. It does **not**
  demonstrate a complete Harness² workflow, arbitrary-code isolation,
  learning gains or automatic promotion.

[design]: ../../plans/live-programmable-harness-2026-11-28/DESIGN.md#9-self-learning-and-self-iteration
[paper]: https://arxiv.org/pdf/2610.14224v1
[reflection]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/core/selection.py#L402-L505
[access]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/docs/EXPERIMENTS.md#web-access
[recipe]: ../SDK.md#compare-two-native-revisions-without-activating-either
[repo]: https://github.com/google-research/harness2/tree/6868817518876de8fd170c6a8354daca273b6191
[recursion]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/core/recursion.py#L354-L578
[selection]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/core/selection.py#L93-L112
[library]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/core/library.py#L43-L151
[schedule]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/core/schedule.py#L523-L617
[ledger]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/core/ledger.py#L15-L34
[experiments]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/docs/EXPERIMENTS.md
[runmark]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/core/runmark.py
[inputtests]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/tests/test_task_input_identity.py
[adapter]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/core/spec.py#L176-L250
[evidence]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/core/context.py#L105-L189
[tree]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/core/tree.py#L336-L390
[oc]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/substrate/opencode.py#L42-L88
[cx]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/substrate/codex.py#L39-L107
[lab]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/benchmarks/lab.py#L508
[jb]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/benchmarks/jobbench.py#L519
[wb]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/benchmarks/workbuddy.py#L664-L666
[demo]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/harness2/demo.py
[bench]: https://github.com/google-research/harness2/blob/6868817518876de8fd170c6a8354daca273b6191/docs/BENCHMARKS.md
[agent]: ../../../crates/aw-agent-core/src/agent.rs#L130
[candidates]: ../../../crates/aw-host/src/service/harnesses.rs#L638
[definition]: ../../../crates/aw-control/src/wire/harness.rs#L159
[instructions]: ../../../crates/aw-agent-core/src/instructions.rs
[hooks]: ../../../crates/aw-agent-core/src/extension.rs#L81
[envelope]: ../../../crates/aw-agent-kernel/src/envelope.rs
[context]: ../../../crates/aw-agent-core/src/context_program.rs#L246
[changes]: ../../../crates/aw-control/src/wire/harness_spec.rs#L56
[loop]: ../../../crates/aw-agent-core/src/loop_strategy_registry.rs#L20
[strategy]: ../../../crates/aw-host/src/harness/strategy.rs
[restore]: ../../../crates/aw-store/src/checkpoint_owner/restore.rs
[turn]: ../../../crates/aw-control/src/wire.rs#L1471
[paired]: ../../../crates/aw-host/src/service/control/paired.rs
[membership]: ../../../crates/aw-store/src/host_operation/paired.rs
[settled]: ../../../crates/aw-store/src/host_operation/settled_trial.rs
[report]: ../../../crates/aw-host/src/harness/evaluation/paired.rs#L111
[catalog]: ../../../crates/aw-control/src/catalog.rs#L42
[activate]: ../../../crates/aw-control/src/wire/candidates.rs#L176
[promote]: ../../../crates/aw-host/src/harness/evaluation.rs#L144
[spec]: ../../../crates/aw-control/src/experiments.rs#L63
[evaluator]: ../../../crates/aw-agent-core/src/extension_registry/evaluation.rs
[limits]: ../../../crates/aw-control/src/wire/harness.rs#L102
[state]: ../SDK.md#keep-durable-state-for-one-agent-in-a-native-host
[children]: ../SDK.md#select-a-new-agents-first-revision
[process]: ../SDK.md#run-a-fixed-process-on-named-git-sources
[abi]: ../SDK.md#bind-abi-3-tools-agent-gates-and-views-from-a-rust-host
[output]: ../SDK.md#read-retained-job-output
[handoffrecipe]: ../SDK.md#coordinate-child-work
[linux]: ../SDK.md#run-an-abi-3-extension-in-a-linux-sandbox
[handoff]: ../CURRENT_HANDOFF.md
[skills]: ../../../src/skills.rs
[bundle]: ../../../src/skill_package.rs
[childprofile]: ../../../src/agent_lifecycle/creation_harness.rs#L112
[fixture]: ../../../tests/host_control/state_coexistence/paired.rs#L228
[learning]: ../../plans/live-programmable-harness-2026-11-28/LEARNING_AND_DELIVERY.md#hp-8--controlled-improvement-and-evidence-bound-promotion
