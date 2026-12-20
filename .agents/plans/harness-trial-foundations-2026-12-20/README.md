# AW — daily coding first, then isolated harness trials

Author: OpenAI (planning assistant)
Owner: @pvl

[Live work and checks](TODO.md) · [Codex / Pi convergence](PARITY.md) · [Harness² consumer](../harness2-parity-2026-12-20/README.md) · [Research](../../docs/notes/harness2.md)

## Decision

**Replace Codex for our own everyday repository work first.** The first
consumer is the person using stock AW. The second is an application comparing
harnesses on isolated tasks. Both use the same Agent, execution owners and
evidence. A usable coding client must not depend on a trial controller.

1. **A1 — Daily coding.** Make the working path usable end to end. Fix
   blockers in the common owners with both consumers in mind.
2. **A2 — F1–F4 together.** While the user works in AW and iterates on UX,
   build the trial-specific foundations **without letting an Agent modify
   itself**. The application supplies policy, not a second execution engine.
3. **[B — Harness²](../harness2-parity-2026-12-20/TODO.md).** Continue with
   H1–H5 on that API. Then address [Pi and the wider program](PARITY.md#delivery-order).
   Existing extension components are available throughout; Pi compatibility
   is not a prerequisite.

This is a focused extension of the supported [M1 profile](../live-programmable-harness-2026-11-28/IMPLEMENTATION.md#m1--complete-programmable-foundation)
and the native [paired trial recipe](../../docs/SDK.md#compare-two-native-revisions-without-activating-either).
It does not reopen the entire programmable harness. Preserve the original
[learning design](../live-programmable-harness-2026-11-28/DESIGN.md#9-self-learning-and-self-iteration).
Take the [shared requirements](PARITY.md#what-to-converge-now) where a
real caller needs them. Keep presentation, search policy, foreign protocol
adapters, generated code and promotion out of ordinary execution.

## A1 — Replace Codex for daily coding

Start from the [existing interactive workflow](../live-programmable-harness-2026-11-28/CODEX_PARITY.md#interactive-coding),
not from a new SDK demo. Target the shipping browser on the private Linux
owner first. Keep the native client usable on the same owner. A user should
be able to go from opening a repository to reviewing a tested change and
continuing work without switching to Codex, scripting API calls or inspecting
the database.

- **Get to work.** Verify one short, repeatable launch and return path
  against the actual binary. Show the chosen workspace, Session/Agent,
  model, tools and approval policy. No silent provider change, expanded
  access or second writer on reconnect. Check the real owner profile;
  standalone `aw web` and `aw agent --web-serve` are not interchangeable.
- **Do a real edit cycle.** Find and read the relevant code, run a failing
  test, inspect progress/output, propose a scoped change, review the actual
  effect, approve or decline, retest and inspect the diff. Preserve unrelated
  local work. Distinguish what the Agent proposed, what ran and what passed.
- **Stay in control.** Steer the intended running Turn, queue a separate
  follow-up, keep useful work moving during clarification, answer without
  losing an unsent draft, and stop or reconnect without repeating a write.
  Use the [original prompt and decision contracts](../../docs/LOCAL-PROTOCOL.md#submit-and-observe-an-exact-prompt).
  Don't use a generic steer to answer a required question. Approval is not
  Tool completion. Restore an existing Session for the next task.
- **Fix the reason someone would switch back.** Missing or misleading
  progress, lost input, unclear scope, a stuck wait, unsafe retries or an
  unusable launch path take priority over a trial API. Keep polish, layout
  experiments and unrelated product parity out of this first pass.

**Prove the workflow, not just its endpoints.** Extend the
[repair fixture](../../../examples/sdk-client/test_web_approval.py) with the
existing steering, question and follow-up behavior. Its
[BrowserClient](../../../examples/sdk-client/test_web_steer.py#L37) sends
HTTP requests; it cannot prove visible progress, draft retention or the
user's ability to reconnect. Drive the shipped renderer too, reusing the
[Chrome setup](../../../examples/sdk-client/test_remote_workspace.py#L91)
where useful. Drop the reply after approval, recover the original decision
and check one actual write, passing retest and reviewed diff. Decline must
produce zero gated writes. Check that the follow-up runs as a distinct Input.
Use a disposable repository and deterministic local provider for repeatable
checks; no account, paid model, remote service or production workspace needed.

**Hand off a usable build immediately.** Give the UX owner the actual
tested artifact, launch/reopen steps, supported provider and approval setup,
one repeatable task, expected result and known limits. Keep the last working
build runnable independently of subsequent Cargo rebuilds. Do not ship test
credentials, seed a real repository with fixture state or launch a service
by implication. For an authorized development preview, verify the intended
user can reach it from pvl-a1; a loopback-only test is not that handoff.

**Daily use is a separate observation.** With the user's chosen provider,
repository and authority, try a normal change and a follow-up. Record what
still forced a return to Codex and fix that first. A scripted provider proves
integration, not replacement or coding quality. If real use awaits the user,
hand over the tested local path and proceed with A2; keep real use open.

## A2 — Keep the coding path working while building trials

The UX owner can iterate independently on the usable A1 build. The foundation
agent owns shared behavior and F1–F4, not the reserved UX lane. Keep one
consumer-facing contract: target and request identity, stream and durable
status, exact decisions, bounded outputs, diff and recovery. Render these
facts; never infer permission to retry from display state. Route reproducible
coding blockers back to the owning layer ahead of speculative work.
Recheck the affected daily flow when a shared owner changes. No dependency
on completed UX work, live benchmarking or a second checkout.

## Integration sweeps

A1 is one usable product cut. F1–F4 are then one foundation sweep, **not
four sequential handoffs**. Change the affected owners together, then
migrate callers and repair the fallout by cause. Prefer replacing a mistaken
in-tree API to maintaining parallel old/new paths. Transient compile and
test failures during the refactor are fine. Do not disrupt the working
user build, disable a test, or hand off red as finished. Run narrow checks
for design risks and a combined gate after each sweep. Do not wait for
approval between slices.

This flexibility applies to source within scope, **not** accepted data,
published compatibility commitments, external consumers or live defaults.
Never run through a broken authority, journal, isolation or disclosure
boundary. If a profile needs a durable change, block that profile and
continue the others. No implicit compatibility migration.

## Architecture

| Concern | Existing owner | Boundary |
|---|---|---|
| Task, editable subset, orchestration, purpose and stop decision | Application or explicitly registered Action | An editor returns proposed data. No built-in optimizer role, policy engine or second Agent loop. |
| Revisions and exact installed components | [Harness definitions](../../../crates/aw-control/src/wire/harness.rs), [Host preparation](../../../crates/aw-host/src/service/harnesses.rs) | Metadata is inert; resolve against a frozen inventory. A pin, diff or successful preparation is not a grant. |
| Execution and durable intent | Original Agent, TurnMachine, TurnJournal, Input, Jobs and Process owners | Same admission, current grants, writer epoch and effect receipts as ordinary work. No execution from a report or cursor. |
| Mutable starts and source lifetime | Host, [State](../../docs/SDK.md#keep-durable-state-for-one-agent-in-a-native-host), [Checkpoint restore](../../../crates/aw-store/src/checkpoint_owner/restore.rs), Sandbox | Reuse immutable inputs; never alias an arm's writable State, history or filesystem. A fork is not an environment clone. |
| Behavioral evidence | Original [Turn](../../../crates/aw-store/src/turn_observation.rs), Tool, Job, source and disclosure owners | Bounded projections, current access checks and explicit omissions. No raw journal export or competing record of truth. |
| Independent comparison | [Control admission](../../../crates/aw-host/src/service/control/paired.rs), [Store membership](../../../crates/aw-store/src/host_operation/paired.rs), [evaluation](../../../crates/aw-host/src/harness/evaluation.rs) | A paired slot is neither an exploratory stage nor proof the intended revision ran. A provisional report is not permission to activate. |

Prefer small functions on these owners. Let stock AW and one maintained
public-API trial example expose gaps. If the APIs suffice, finish with the
working consumer and its behavior check. No universal trial trait, new crate per
role, global scheduler, alternate receipts or mandatory dependency on
learning. Keep the portable kernel and reduced profiles free of this work.

## F1 — Run two exact revisions

The [native example](../../../examples/sdk-host/src/native_harness.rs)
demonstrates preparation and **switching one Agent's route**. Keep that
example intact. The [offline comparison](../../../tests/host_control/state_coexistence/paired.rs#L228)
has the right execution path but uses test-only site and installation helpers.
The durable [application facade](../../../src/lib.rs#L27) already exports the
real router and Actor owner. Don't build a second runtime.

**Entry:** [harness_trials](../../../examples/harness_trials/main.rs) under
[aw-cli](../../../Cargo.toml), gated on `durable`. See the
[SDK recipe](../../docs/SDK.md#compare-two-native-revisions-without-activating-either).
It uses `aw` at the composition root, not as a dependency of `aw-host`. Keep the reusable
work on the existing library owners and the eventual H policy in the
example. No imports from tests, private constructors or CLI subprocess
protocol. Use a deterministic in-process Provider, no credentials or network.

1. Follow [site setup](../../../tests/host_control/state_coexistence.rs#L23)
   and [native installation](../../../tests/host_control/state_coexistence/native.rs#L238)
   with only the components needed. Under one stable control origin, use
   `fork`, `prepare_native` and `diff`. Resolve the exact revision against
   each private installation and `bind_native` there, not on the parent.
2. Attach [actor_owner::Service](../../../src/actor_owner.rs) to each
   private Agent. Register it with [agent_jobs::Router](../../../src/agent_jobs.rs#L489).
   [Existing implementations](../../../src/agent_lifecycle.rs#L273) satisfy
   [Control](../../../crates/aw-host/src/service/control.rs#L159). Use an
   ordinary keyed send for exploration, then the original owner's
   `admit_next_queued` and `run_once`. Drive each admission **once**.
3. Resolve the original operation and allocated Turn. Check
   [for_turn](../../../crates/aw-host/src/service/harnesses.rs#L627) and,
   for an eligible ordinary settled send, [settled_trial](../../../crates/aw-host/src/service/control.rs#L659).
   Keep that path distinct from F4 membership.

**Behavior to demonstrate:**

- Pin one task, initial evidence, allowed Tools, model target and baseline.
  Fork, change only instructions, prepare, inspect the normalized diff and
  reject out-of-scope edits **before** starting the variant. Use exact
  installed handles, not a name resolved again after preparation.
- Run on two fresh private Agents. Record the original operation keys,
  Input and exact Turn. Match each historical admitted revision and digest
  with the intended one, not a later live binding. Compare an observable
  change in the result without activating anything on the parent. Like the
  [offline Provider](../../../tests/host_control/state_coexistence/paired.rs#L55),
  respond to the projected messages and actual Tool result, never an arm
  ID, expected score or out-of-band flag.
- Separate the controller from a parent Turn holding the same root.
  Ordinary sibling serialization is valid, not a reason to bypass admission.

## F2 — Isolate work, bound spend and recover original operations

- One authorized immutable start per task; separate mutable histories,
  publishers, queues and output locations. Match the initial State value,
  not its writer. Start with text and read-only sources; private State can
  change. For source-backed work, require a
  supported snapshot and independent destination before allowing writes.
  Never probe a live deployment, external send or irreversible mutation.
- Charge all actors against **one** bounded allowance. Reserve before
  admission, including retries and children. Account for model attempts,
  Tool calls, output, concurrency and deadlines; carry unknown usage as
  unknown. A per-Turn limit is not an aggregate token or money cap. Refuse a
  requested hard cap if the host cannot enforce it.
- Save the decision, stage identity, original origin/key and request identity
  before submitting. Bind owner-allocated IDs as they become available.
  Reopen via the original receipt and exact Input/Turn.
  Keep reservation accounting across restart or stop if it cannot be proven.
  A changed task, source, revision or grant cannot silently reuse a result.
  A lost response or absence of a lookup is not authority to dispatch again.
- Cancellation stops new admissions. Cancel admitted work through its
  original owner. Distinguish requested, delivered, settled and unknown;
  never treat cancellation as proof of physical cleanup.

Reuse the [existing recovery distinctions](PARITY.md#codex-strong-local-pieces-not-complete-daily-delivery).
An absent reply calls for a read. A queued Input without a Turn is not a
running Tool. An entered effect with no known result is not retryable. An
unanswered required question is not an unstarted prompt. Keep a revoked
read distinct from an empty result. Do not mint a generic resume token.
[HarnessLimits](../../../crates/aw-control/src/wire/harness.rs#L102) bounds
rounds, calls, children, depth and output, not money. The fixture's
submission semaphore alone cannot enforce total spend:
bound the offline workload and reserve its worst case before each admission,
including controller work. An unknown attempt cannot return free credit.

## F3 — Release useful evidence, not private execution state

Serve the minimum needed to compare behavior: intended and admitted
revision, approved input references, Tool names/status and selected
observations, bounded artifact references or public result, usage coverage,
errors, truncation and unresolved effects. Prefer existing [Job reads](../../docs/SDK.md#read-retained-job-output)
and [Tool events](../../../crates/aw-agent-core/src/agent.rs) over a new
trace API. Live events alone are not durable recovery evidence.

The host selects what each recipient may see; roles are application data.
Authorize at capture and recheck at release, including after a callback and
on reuse. No hidden reasoning, secrets, unrestricted source bodies, private
Tool arguments or judge labels in editor material. Changed authority must
redact or refuse, never serve a stale cached projection. If only a
reference or incomplete output survives restart, say so; do not regenerate
it by replaying work.

Reuse the [admitted context evidence](../../docs/SDK.md#explain-which-one-shot-attachments-a-turn-used)
when relevant. A proposed context, a live callback and a historical
projection have different lifetimes. Do not prepare new context plans
just to inspect a run. A reader can lose access after execution. Retain
only the minimum references and re-evaluate visibility; never infer that
a Tool succeeded from the absence of an error in a partial view.

## F4 — Prove the independent validation boundary

Run a fresh paired check using the [existing profile](../../../crates/aw-control/src/experiments.rs)
on a separately released case. The controller knows which revision it is
trying; the independent judge owns the label. Submit new members, read the
roster, resolve settled members and build one provisional report. Never
retroactively enroll F1 sends or count a shared reference twice. Preserve
missing vs failed vs scored-zero cases and incomplete billing coverage.
Use `submit_trial → trial_members → settled_member → provisional_report`.
If the Store generation changes, discard the partial projection and
reread the roster. Stay within the native 256-slot total and text profile.
Rebuilding runs the local scorer, not the workers. It is neither a wire
operation nor authorization to change a binding.

**Handoff:** the public example can run, recover, disclose and compare
without optimizer-specific code in any shared owner. Move directly to
[the first Harness² step](../harness2-parity-2026-12-20/TODO.md). Do not wait for
a wire experiment service, sealed reports, general SDK expansion, live
provider credentials, generated code or production activation.

Changes to existing schema, protocol or durable format require separate
approval. If a real owner gap requires one, specify the smallest change,
compatibility and blocked profile; continue the supported offline work.
No global storage, permissions or execution changes by implication.
