# What Codex, Pi and Harness² need from the same AW foundation

[Architecture](README.md) · [A1 and A2](TODO.md) · [Batch B](../harness2-parity-2026-12-20/TODO.md) · [Original HP work](../live-programmable-harness-2026-11-28/TODO.md#hp-4--client-and-transport-expansion)

**Priority: use AW instead of Codex for daily coding.** Use the
[local coding build](../../docs/BROWSER-WORKSPACE.md#use-aw-for-daily-coding)
while the trial-specific foundations and Harness²
are built. Use current Pi-like capabilities where helpful, not full Pi
compatibility as an entry requirement.

**Decision:** share execution, authority, recovery and evidence. Do not share
application policy. A user fixing a repository, a package author adding a
Tool and an editor comparing variants all need to know **what actually ran,
under whose authority, what survived, and what may still be shown**. Only the
last needs search, lessons or scoring. Ordinary callers pay for none of those.

Baseline: `3dd34985` plus local routing work. See the [A1 checks](TODO.md#tests-and-verification)
for the subsequent local build. Status stays with the linked owners.
The comparison targets are the repository's historical **Codex 0.174.0** and
**Pi 1.8.0**, not latest releases. No upstream binary or live model was run.
Compare useful workflows first. Compatible file formats, wire clients,
foreign packages, hosted deployment and measured quality are separate claims.

## What to converge now

| Need | Concrete reuse across consumers | Place and acceptance |
|---|---|---|
| Exact work and configuration | A coding client reconnects to its original work; a package pins its implementation; a trial distinguishes proposed from admitted behavior. | **A1 → A2 / F1.** Reopen the right work first. Reuse revision, Agent, Input and Turn owners. Compare the historical binding and actual inference target, not the current selection. A pin is neither authority nor proof of dispatch. |
| Separate working copies | Dirty editor state, a private child and a candidate all need a defined input cut, not incidental access to the latest workspace. | **A1:** review against the correct checkout and preserve unrelated changes. **A2 / F1–2:** start from one authorized value and ordered sources. Fresh histories, writers and output roots. Reuse immutable inputs. No writer from production, workspace switch or silent writeback. Defer writable repository trials until isolation is proven. |
| Intervention, budgets and loss | A steer changes one live Turn; a follow-up is another Input; a callback or child spends from its enclosing allowance. A missing reply says nothing about effects. | **A1:** keep submission, control and effect identities distinct. Read the original after loss. **A2 / F2:** add a shared reservation before admission. Neither a new key, a replacement Process nor a new Turn is recovery. Keep unresolved work inspectable. |
| Context and disclosure | A reviewer needs a diff or failure, a View needs eligible facts, an editor needs contrasts. None needs a journal dump. | **A1:** show progress and review through current source, Tool, Job and Turn reads. **A2 / F3:** reuse those facts for different audiences. Show admitted ordering, truncation and missing material where available. Recheck after callbacks and on reuse. Scope release per recipient; no secret arguments, hidden reasoning or leaked labels. |
| Comparison and cost | A coding test result and a judge score both need evidence and honest coverage, but are not the same observation. | **A2 / F4, B / H5.** Separate an executed outcome from a verdict. Count real attempts, not slots. Report missing, unsuccessful, unscored and zero separately. Never feed exploration back as held-out evaluation. |
| Programmability | Pi-like Tools, skills, children and filters are also Harness² editable components. | **B / H1–4.** Compose installed native or ABI 3 members under the original grants. Exercise a real veto, bounded helper, scoped memory, delegated result and lazy skill. No per-role engine or extension-only copy of State, Tools or Jobs. |

A change belongs in a shared owner when two callers would otherwise duplicate
an invariant, or a public caller cannot uphold it. **Not** a reason to unify
wire envelopes, make every client a trial, add fields for hypothetical future
adapters, or put a coding role in the Agent. Use the existing types directly
where possible. A local controller may retain decisions and references; it is
not another authority on execution status.

## Codex: strong local pieces, not complete daily delivery

The [HP-10 list](../live-programmable-harness-2026-11-28/TODO.md#hp-10--incremental-migration-and-delivery)
has **32/35** selected Codex items checked, **32/39** including the four
broader migration/delivery rows. The three unchecked Codex rows bundle
(1) owner-loss and remaining direct-prompt recovery, (2) live vision and
(3) real connector/head publication/deployment. **Not a product percentage.**
The [combined browser case](../live-programmable-harness-2026-11-28/CODEX_PARITY.md#interactive-coding)
passed on the local A1 build with a scripted provider. Real everyday use and a fair upstream
comparison are distinct from both the fixture and the checklist.

The pinned [App Server](https://github.com/openai/codex/blob/rust-v0.174.0/codex-rs/app-server/README.md)
and [protocol](https://github.com/openai/codex/blob/rust-v0.174.0/codex-rs/app-server-protocol/src/protocol/common.rs)
separate thread lifecycle, start/steer/interrupt and item-scoped questions,
commands, changes and approvals. Map intent to AW owners, not method names.

| Workflow | Existing AW evidence | What it does **not** prove |
|---|---|---|
| Local repair | Native read, edit, add/update patch, Process and Git Review. [Chrome repair](../../../examples/sdk-client/test_web_approval.py) combines live controls, failed test output, review, lost-reply recovery, retest, denial and reopening. | Not everyday model quality. AW's [patch grammar](../../../crates/aw-tools/src/patch.rs) lacks inline [move/delete directives](https://github.com/openai/codex/blob/rust-v0.174.0/codex-rs/apply-patch/src/parser.rs); separately granted filesystem Tools are not grammar compatibility. |
| Intervention | [Steer](../../../examples/sdk-client/test_web_steer.py), [queued follow-up](../../../examples/sdk-client/test_web_followup.py), [questions](../../../examples/sdk-client/test_web_question.py) and [side conversation](../../../examples/sdk-client/test_web_side.py) exercise distinct live paths. Approval covers a particular effect; clarification supplies data. | Reconnect to a live responder is not recovery of an unanswered required call after its owner dies. An answer cannot grant a write. |
| Direct submission | [Saved locator](../../docs/LOCAL-PROTOCOL.md#migrate-a-saved-prompt-locator-for-lookup), [native owner](../../../src/web/native.rs) and [SDK](../../../crates/aw-client/src/lib.rs) recover the canonical target, including verified v1 migration. Explicit resume exists for eligible accepted **unstarted** private text. | Not arbitrary interrupted work, all media/schema profiles, stock pre-dispatch kill timing, or full browser/IDE gesture and original-data retention. |
| IDE and isolated execution | [Real VS Code](../live-programmable-harness-2026-11-28/CODEX_PARITY.md#real-ide-selection-review) covers versioned one/multi-file review, dirty Git handoff, subsequent live controls and typed Job I/O. [Linux Bash](../live-programmable-harness-2026-11-28/CODEX_PARITY.md#isolated-bash-cancellation-and-owner-loss-9-december-2026) covers scoped approval, isolation, cancellation and loss. | No general platform or containment guarantee. A terminal Job or cancellation receipt does not prove descendant cleanup. |
| Media and retrieval | [Attachments](../../../examples/sdk-client/test_web_attachments.py) and [structured answers](../../../examples/sdk-client/test_web_structured.py) exercise ordering, schema validation and recovery. [MCP search/open](../live-programmable-harness-2026-11-28/CODEX_PARITY.md#search-and-opening-pages) returned a fixture marker and source URL. | Transport is not image understanding. Loopback is not live relevance, authorization, citation quality or a compatible search event stream. |
| Hosted delivery | [Pinned worker](../live-programmable-harness-2026-11-28/CODEX_PARITY.md#pinned-isolated-repository-worker) repaired and retested, retained original results and exposed unknowns on hard loss. [Draft publisher](../live-programmable-harness-2026-11-28/CODEX_PARITY.md#explicit-reviewed-draft-publication) used a fixture and an already published reviewed head. | Not a live connector, publishing a head, real draft delivery or deployed hosting. Those need explicit repository, credential and deployment decisions. |

**The hard recovery gap.** The [required question](../../../src/web/composer_input/question.rs)
checks durable progress but waits on a live `oneshot`. An accepted queued
Input can survive without a worker; an already running model/Tool continuation
cannot be reconstructed from that receipt. A1 must expose this distinction,
not implement [§10.4](../../docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-10.md#104-paused-coding-checkpoint--durable-unanswered-required-question).
When separately resumed, prove the same Input, Turn, call, dependency, context,
provider and pins, prior effects and new authority after hard loss. Answer once
or stay inspect-only. Never synthesize a continuation from the transcript.

## Pi: replace the old estimate with profile-level evidence

The [December comparison](../../docs/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-10.md#7-current-actual-phase-and-product-parity-status)
grouped four substantial native areas, one partial and three pending. Its
**~56% is obsolete**. [DL-200](../dl200-unified-jobs-agent-events-2026-11-20/TODO.md)
qualified substantial local ABI 3 and author SDK paths after that count.
The old HP-6 parent boxes understate implementation; DL-200's 43/43 does not
close the broader [HP-6 acceptance](../live-programmable-harness-2026-11-28/AUTHORING.md#reload-packaging-and-acceptance).

| Pi workflow | Existing AW evidence | Remaining distinction |
|---|---|---|
| [Sessions](https://github.com/earendil-works/pi/blob/v1.8.0/packages/coding-agent/docs/sessions.md) and [compaction](https://github.com/earendil-works/pi/blob/v1.8.0/packages/coding-agent/docs/compaction.md) | Branches, [ordered context](../../docs/SDK.md#explain-which-one-shot-attachments-a-turn-used) and [Store projection](../../../crates/aw-store/src/context/mod.rs) separate additive context, compaction and summary generation. [Pi JSONL](../../../crates/aw-session-format/src/lib.rs) imports v2/v3 and exports visible dialogue with limits. | Not lossless tree or runtime migration. Flattened summaries are untrusted context; omit private reasoning, surface omissions, never inherit grants or resume effects. Do not reopen the historical context rewrite. |
| Local CLI, TUI and [RPC](https://github.com/earendil-works/pi/blob/v1.8.0/packages/coding-agent/docs/rpc.md) | Native CLI, attached Rust, AW control, streamed events, receipts, interruption and follow-ups have working profiles. | Pi commands, events, extension UI requests and response correlation are a separate wire contract. No compatibility claim from similar verbs. |
| Application-defined agents | [Funded private children](../../docs/SDK.md#create-a-private-child-on-the-running-owner), selected revisions, original Jobs, history, cancel and [plan/work/review](../../docs/SDK.md#try-the-native-context-and-strategy-recipes). | Reuse them for H4; do not add planner/reviewer roles to the kernel or assume an external subagent package runs unchanged. |
| MCP | Explicit stdio and HTTP clients, scoped tools and [attached profiles](../../docs/SDK.md#acknowledge-output-after-processing-it), selected Tasks recovery. | Bearer configuration is not OAuth discovery/registration/login. Broader negotiated tasks and transports require actual peers. |
| Web and remote | [Workspace checks](../workspace-views/TODO.md#uncommitted) supersede the old 503: two-node protected Files/Git/committed Agent reads, reconnect, withdrawal, offline/stale/expiry and selected same-owner post-ACK failures passed. | Not arbitrary remote execution, distinct-Actor PTY transfer, broker crash/reboot or all native platforms. Choose the actual Pi Web client/version before promising interoperability. |
| Dynamic runtime | [Process owner](../../../crates/aw-extensions/src/lib.rs), explicit ABI 2/3 selection, scoped callbacks, atomic member publication and [retired-set restart](../../docs/SDK.md#restart-one-retired-abi-3-member-set). Selected read-only [Linux Sandbox](../../docs/SDK.md#run-an-abi-3-extension-in-a-linux-sandbox) qualified. | [Native live reload](../../docs/SDK.md#reload-a-configured-live-abi-3-package) changes selected implementations after drain, not State contracts or grants. [Explicit original Actors](../../docs/SDK.md#fence-a-package-shared-by-durable-actors) fence detached Jobs and native continuations on one Store. [Local withdrawal](../../docs/SDK.md#withdraw-a-configured-live-abi-3-package) removes an idle offer without deleting State. No automatic discovery of users or remote maintenance. |
| [Extension authoring](https://github.com/earendil-works/pi/blob/v1.8.0/packages/coding-agent/docs/extensions.md) | [Real TS/JS SDK](../../../examples/process-extension-ts/README.md) includes Tools, gates, prompt visibility, Views, Actions, Handlers and selected host ports including State, events and bounded UI interactions. [Action State](../../docs/SDK.md#release-one-state-key-to-a-process-action) uses the native CAS owner. | Not Pi's in-process commands, renderers, arbitrary UI, providers, session hooks or unrestricted host access. Discovery is not attachment. Qualify one integrated author workflow, not every manifest permutation. |
| [Skills](https://github.com/earendil-works/pi/blob/v1.8.0/packages/coding-agent/docs/skills.md) and [packages](https://github.com/earendil-works/pi/blob/v1.8.0/packages/coding-agent/docs/packages.md) | [Explicit local skills](../../../src/skills.rs), project resources, installed components. [append_skill](../../../crates/aw-control/src/wire/harness_spec.rs) copies the selected body into instructions. | Pi advertises metadata then loads instructions on demand. H4 should prove that behavior, not npm/Git installation or extension, template and theme compatibility. Select a named versioned external package and declare adaptation vs unchanged execution separately. |

## Delivery order

**A1 — Use AW.** [Try the tested build](../../docs/BROWSER-WORKSPACE.md#use-aw-for-daily-coding).
Record any reason to return to Codex on an authorized task and follow-up.
Fix launch, intervention, review and recovery blockers first. A true
owner-death continuation remains distinct from reconnecting to a live owner.

**A2 and B — Develop alongside actual use.** Keep the approved coding
path available to the user and UX owner. Reuse the working parts of
HP-4/5/6, the native subset of HP-7 and a bounded application of HP-8.
Keep HP-9's actual target and uncertain usage. [Catalog schemas](../../../crates/aw-control/src/catalog.rs)
for `experiments.compare` and `extensions.reload` are not endpoint discovery.
A provisional result and [policy check](../../../crates/aw-host/src/harness/evaluation.rs)
are not sealed evidence or activation.

**Then Pi and the wider plans.** The [installed review example](../../../examples/process-extension-ts/README.md#run-one-installed-review-package)
passed through the real host: Tool, veto, View and typed State, bounded
nested calls, denied re-entry, uncertain timeout, Handler suspension and
recovery without replay. `--reload` adds locations on the next Turn after
drain, incompatible State refusal, atomic publication and reauthorization.
For a shared package, retain the original Services before admission.
Any parked Hook, Job reservation, detached Process or backing worker
blocks reload and withdrawal. `--withdraw` removes the live offer, then
explicitly reinstalls and recovers the original count and receipt.
Keep installation outside AW. Test a named foreign package separately.
Select further client, transport and delivery profiles from the [owning plans](../live-programmable-harness-2026-11-28/TODO.md#hp-6--dynamic-process-runtime-and-tsjs-authoring)
against actual needs. Do not wait for H6 or a hosted deployment to do
independent local work.

**Measure separately.** For the [coding comparison](../live-programmable-harness-2026-11-28/CODEX_PARITY.md#L646),
use independent clean copies of the same base, task, tests, model where
available, tool/network permissions, budget and approval rules. Record
outcomes, human interventions, elapsed time and reported usage, including
unknowns and mismatches. Neither that comparison nor Harness² quality can
be inferred from local fixtures. Live providers, datasets, generated code,
connectors, publication and deployment have independent authorization gates.
