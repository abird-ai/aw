# Current handoff — AW programmable harness

## Release candidates

- **AW 0.17.0:** both hosted jobs passed on the [published source
  `45c9546d`](https://github.com/abird-ai/aw/actions/runs/52312191469).
  The same product inputs (`ab5302c6`) passed all five builds and the
  [Linux x86_64 installation and upgrade](../plans/release-readiness/TODO.md#current-candidate).
  The JSONL lock fix followed the earlier failure at `65ff0d4d`.
- **Dotlink 0.18.0:** the original `8a49dc4` candidate was not equivalent
  to 0.17.9. The audit found false background success, incomplete pipes
  reported as EOF and overlapping grant failures. The corrected local
  `f725efa` uses the [shared fixes](../plans/017-shared-runtime-convergence-2026-11-18/PORT-API.md)
  from `45c9546d`. It passed 761 source tests, five builds, exact assembly,
  Linux x86_64 install and direct stdio checks. Bubblewrap ran with the
  development build. The portable release refused a bare Nix-store
  launcher; it still needs a host-selected one. The [last hosted run](https://github.com/abird-ai/dotlink/actions/runs/52116284346)
  predates the Job and Windows corrections. DL-150 remains open for
  cross-process redelivery and native filesystem acceptance. Clients
  need fresh MCP discovery and `jobs_*`, not a schema-number change.
- **Neither release is tagged.** Cross-builds are not native runs.
  Dotlink publication, further pushes, dispatch, signing policy and
  distribution require separate approval. Later AW Workspace, CLI and
  extension changes are outside both release checks. Keep the daily
  executable separate. On L5, `target/aw-daily/aw` was present at takeover
  but missing at the later check. Verify its location before daily use;
  `target/debug/aw` is not a replacement.

## Parallel delivery

**Verified offline:** a saved coding task read one file, edited another
and lost the owner after a connection refusal. An independent Session
progressed. Restart with explicit disclosure and Queue consent answered
from the saved results, then ran both pinned follow-ups in order without
Tools. No repeated edit. Ambiguous dispatch still requires inspection.
[Session continuity](../plans/session-continuity/README.md) ·
[Dependencies and checks](../plans/session-continuity/TODO.md).

Current local scope: [saved-Agent controls](CLI.md#inspect-and-queue-work-on-the-current-agent)
in the terminal and Workspace include revision-checked edit, move, pull,
drop and pre-Run recovery. Close a missed delivery before advancing the
Session. A witnessed answer and a proven failure before dispatch are
distinct outcomes; neither closure sends anything.
[SQLite v81](STATE.md) is fresh-only:
no in-place upgrade. Private Input labels survive authorized reloads.
[Browser Find](BROWSER-WORKSPACE.md#find-and-reuse-a-prompt) searches an
idle owner's saved inputs without adding labels to the transcript.
[Remote filtering](CLI.md#protected-remote-agent-reader) needs a separate
grant and returns positions only in the displayed opening prompts.
[Chat budgets](STATE.md#chat-attempt-budgets) cover starts, plus tokens
and USD with trusted executor bounds. Stock execution supports starts only.
The installing SDK owner can change amounts without resetting usage.
A verified funding transition can rearm a consenting credit wait without
refunding the previous attempt or shortening a provider reset.
Pending retries retain their due time but must fit current host limits.
An owner-wide claim can skip a blocked Session. A targeted retry never
switches Sessions.
[Scheduled work](STATE.md#scheduled-pipeline-handoff) parked before Agent
intent yields to independent intervals already due.
After a forced exit during an unknown call following a file edit, two
queued messages survived two reopens. The affected Agent required inspection;
another Session on an independent root continued. Store open never dispatches.
[Open Queue](BROWSER-WORKSPACE.md#manage-pending-browser-follow-ups)
can copy a proven unstarted delivery before retiring it or close a witnessed
result without resending. The private local socket offers filtered prompt
history and separately negotiated Queue status and controls. Use the
original gesture for lost native composer deliveries. Native control
recovery copies only a provably unused update.
[Named recovery](CLI.md#check-named-agents-without-opening-a-terminal)
checks up to 32 Agents, named or discovered from private opted-in openings.
Follow releases the owner between checks. For a named Agent only, a
settled native Read or Read then Edit plus positive non-dispatch can
qualify for a new answer-only attempt on the original branch. Require
original consent, live ceilings, new disclosure authority and the exact
credential-free native Ollama or stock llama.cpp request. Never reconstruct
a private continuation or replay the Tools. In-flight effects, missing
checkpoints and cold interrupted delegations remain inspection holds.

Run these outcomes concurrently; the existing plans retain their checklists:

| Track | Independent work | Integration point |
|---|---|---|
| Continuity | Provider evidence and policy, [shared budgets and renewal](../plans/session-continuity/BUDGETS.md), recovery and claim analysis, queue controls, client status | Recheck limits before dispatch and on restart. Review durable changes before implementation |
| [Daily coding](../plans/harness-trial-foundations-2026-12-20/TODO.md) | Concurrent file and Git review, terminal and draft flow, native narrow and browser phone layouts | Exercise the interrupted task above, then owner review on real work |
| [Multi-Agent](../plans/session-workspace-ux/TODO.md) | Family and concurrent Session navigation, execution roots, follow work from Now to Job, Turn and edit | Consume authorized owner projections. Add controls only on qualified bindings |
| [Providers](../plans/provider-contracts-2026-12-20/TODO.md) and [harness](../plans/harness2-parity-2026-12-20/TODO.md) | Extended operations, SDK and Pi interoperability, local package lifetime | Share failure and receipt semantics; keep live billing, generated code and H6 gates separate |
| [Distributed recovery](../plans/workspace-views/TODO.md) | Handoff failure timings, remote visibility, custody and loss analysis | Exact owner and physical-host checks. No implicit [restore activation](../plans/restored-state-authority/TODO.md) |
| [Releases](../plans/release-readiness/TODO.md) | Keep the qualified candidates separate from development | Approved source, native hosts, trusted launcher and distribution gates; no product dependency |

Use direct implementation for independent domains and private proposals
for overlapping changes. One coordinator integrates on main and serializes
builds and other expensive work across AW and Dotlink. Reuse the existing
end-to-end journeys in combined gates rather than gating each helper.

## What remains after packaging

1. **Use the product for a real change and follow-up.** Start with
   [A1](../plans/harness-trial-foundations-2026-12-20/TODO.md) and
   [Session Workspace](../plans/session-workspace-ux/TODO.md). Can a
   reviewer explain an edit, find the responsible call and return to the
   right draft? Check native narrow and browser phone layouts with the
   owner. Record why they needed another tool, not another parity score.
2. **Make live work understandable before adding controls.** Native
   [file Activity](WORKSPACE.md#native-surfaces) compares the held preview
   with observed edits. **F1 → & → Ctrl+O** inspects visible descendants
   without switching writers. A resumed Agent can match one exact additional
   Files reader. **Now** reports observed foreground waits. Job pages show
   node dependencies and available owner retention, not logs or controls.
   Extend attribution to child Agents and remote sources only with proof.
   Keep Job inspection distinct from input, ACK and cancellation. Reuse the
   [qualified Job owners](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md);
   the 43/43 local scope is complete.
3. **Prove recovery before expanding remote execution.** Protected reads
   are not execution or terminal custody. [Workspace views](../plans/workspace-views/TODO.md)
   still need physical-host and failure checks. Strong containment,
   host-crash settlement and private multi-executor custody need explicit
   design approval. [Offline review](STATE.md#inspect-a-quarantined-composite-linux)
   returns counts, not authority. Restored State stays inert until independent
   human approval, cross-clone fencing and effect reconciliation are proven.
4. **Qualify external claims separately.** [Provider billing and media](../plans/provider-contracts-2026-12-20/TODO.md#remaining-work),
   wider host integration and [H6](../plans/harness2-parity-2026-12-20/TODO.md)
   need their own access, spend or containment decisions. Offline H1–H5
   do not establish live quality. Do not gate local coding on benchmark
   adapters, firmware or speculative architecture work.

## Provider contracts — offline work

**[Copy-ready prompt](AW-LIVE-HARNESS-NEXT-AGENT-2026-12-10.md)** · [Active queue](../plans/TODO.md) · [UX work and checks](../plans/session-workspace-ux/TODO.md)

- **[Remaining provider work](../plans/provider-contracts-2026-12-20/TODO.md#remaining-work).**
  [Named connections and OpenRouter inputs](../plans/provider-contracts-2026-12-20/TODO.md#named-profiles-and-openrouter-inputs)
  passed offline (`e7c87144`, `e61f0f88`). For another media operation,
  establish the codec, executor, custody and billing scope first.
  Reproduce any new contract mismatch offline before changing behavior.
- **Verified offline:** [split usage and route conflicts](../plans/provider-contracts-2026-12-20/TODO.md#metering-and-rate-coverage)
  and [model preflight, snapshots and media replay](../plans/provider-contracts-2026-12-20/TODO.md#live-snapshot-admission).
  [Device admission](../plans/provider-contracts-2026-12-20/TODO.md#device-admission)
  and [private window checks](../plans/provider-contracts-2026-12-20/TODO.md#live-and-remote-compaction)
  passed. See the provider TODO for the exact test counts and which
  revisions ran the CLI, recovery, Chrome and PTY checks. Two existing
  minimal warnings. No live provider, invoice or owner UX acceptance.
  Chrome's open command output check was intermittent after steer/queue;
  the unchanged binary passed on rerun.

- **Provider checkpoint.** [Snapshot selection](SDK.md#require-a-model-snapshot)
  is available in the SDK and CLI. Conflicting rows (including Gemini
  generation exclusions), malformed limits, method lists or pagination
  fields fail refresh without replacing the prior snapshot. This includes
  malformed tool and thinking containers, native reasoning flags and
  Messages lifecycle values. Local filters do not hide duplicate
  conflicts during refresh. A valid refresh saves new observations
  before resolving the local list, even if a model's settings then fail.
  No migration or grant. Local context limits apply to generation
  even without a snapshot.
  `aw model show` resolves the requested ID, not unrelated catalog rows.
  `aw model price show` can show a saved rate for an allowed unlisted
  model without claiming its generation defaults work.
  A personal capability correction cannot lift a selected snapshot denial.
  Gemini model paths and Azure deployment names are checked during
  generation preflight, not just when constructing the URL. Configured,
  replacement and cached candidates use the same native path checks,
  including when slash completion falls back to configured IDs.
  Azure uses the deployment ID for policy, URL and body. The profile's
  `token_field` changes the wire key only.
  Local memory-only JSONL print reports saved and Session policy
  failures, missing model and incompatible Agent selection before
  the Turn, even with a valid request override.
  In an already selected SDK Turn, use the effective generation contract
  for media and visible tools, including any tighter snapshot limits.
  With live generation options, reject incompatible projected tool
  history or declarations before starting a Turn. DeepSeek thinking with
  tools requires live continuations, including on older assistant messages.
  Recheck the selected grant between protocol and metadata callbacks.
  OpenRouter checks inherited controls and schemas attached later.
  On Responses, resetting verbosity preserves a permitted strict schema.
  The CLI keeps Low verbosity and the schema through a tool follow-up.
  Verified next-Turn restoration of verbosity, Ollama thinking and
  Messages manual budgets. Bare and prefixed Gemini IDs share a URL,
  not model policy or tool evidence. A selected refusal also excludes
  retained call history, even when the display projects support.
  Check only transmitted efforts against a supplied list. This includes
  OpenRouter `"none"` and DeepSeek levels, not deterministic Chat,
  native Ollama or the Messages and DeepSeek off switches.
  Outside OpenRouter, native Chat and Responses discovery retains
  empty parameter lists but uses nonempty lists only as tool evidence.
  SDK parameter facets are normalized. An empty list excludes standalone
  DeepSeek switches, Ollama booleans and Gemini budgets. Nonempty
  lists do not imply support for unmapped native switches.
  Gemini temperature stays independent of observed reasoning defaults. Deterministic
  Chat cannot override default-on reasoning. Its temperature reset
  resolves to zero, subject to the same bounds and write permission.
  Missing metadata remains unknown.
  An inactive personal token cap leaves the inherited cap and source
  intact, even with a reset in the same patch.
  A same-API URL change retains unmanaged generation defaults and resets,
  not endpoint trust, model-specific settings or credentials. Bound
  exact-model rules still follow the selected API kind. Workspace
  and memory-only RPC validate the candidate before switching models.
  RPC also checks the selected profile's allowlist. A rejected memory
  history restore leaves the original Agent and Job owner installed.
  Validate executable SDK profiles before replacing OAuth or persisted
  server accounts. Server authorization remains first; secrets stay lazy.
  Model changes cannot replace a live server registration with a personal
  profile. Only the original local personal grant can add models.
  Workspace checks compaction and explicit accounts before dispatch.
  Reject a different same-user Actor identity before submitting Input.
  Fresh main routing pins the working account, model and destination to
  that live Agent. Check all possible working targets before a classifier
  request; retain the original grant and Session controls.
  For a native SQLite retry hint, check the bound selection before the
  fork and again before authorization. A failed switch can leave a fork
  without consuming an attempt. Routed retries reuse the consumed
  decision with the live Agent's settings. Prior unknowns stay unknown.
  After a process loss, the recovered Run can leave its Actor Input
  unsettled. Check the whole Session before routing or preparing a
  retry. Explicit Input inspection neither retries nor resolves usage.
  It does not free a pre-Run ID. Before fresh routing check the current
  Agent's admission and exact rendered text at the next Turn.
  Native `/retry` checks the last visible Turn's Run. Do not fall back
  to a fresh prompt or an older offer after a refusal. Recovery and
  interactive authorization enforce the original attempt budget.
  Keep retry identity local to that submission. Recheck project trust;
  the stored prompt is already rendered in both CLI builds.
  Only the original actor can confirm. Recovery can create `waiting_user`;
  the host must obtain consent before authorization and journal binding.
  Recovery and explicit autonomous scheduling both wait for inspection.
  Check the physical root and the child's own delegation effects.
  Parent acknowledgement does not clear a child's hazard or schedule a retry.
  OAuth Responses omits advisory token and temperature preferences after
  policy resolution and refuses required tuning before refresh.
  An explicit output ceiling can make a saved personal Messages or
  OpenRouter budget inactive. A lower output default is not a ceiling.
  After a cap reset, Messages uses 4,096 or the lower shared ceiling.
  A selected snapshot rejects an excessive cap rather than reducing it.
- **Tool identity.** Check the sole Chat or Gemini candidate's index
  on every frame. Only function calls are supported on Chat and native
  Ollama. A malformed Gemini role or call ID is not an omission.
  Messages needs a tool input object from the initial block or JSON
  deltas. Do not substitute `{}` when both are absent.
- **Stream completion.** Native Ollama waits for the complete HTTP body
  after `done:true`. Extra records or body loss block tool execution.
  Gemini also waits for HTTP EOF and rejects unfinished SSE data,
  even after an earlier `STOP`. A malformed non-null Gemini finish
  or prompt-block reason is a protocol error, not an omission.
  Chat and Ollama distinguish omitted or null reasons from malformed
  values. Only the former can allow an implicit stop.
- **Responses tool calls.** Reject an index shared with a non-function
  output item before releasing calls, with or without a private window.
  A malformed explicit index or final argument field blocks release
  even if the aggregate repeats the call. Later bytes cannot repair
  a completed argument string. Confirm each call independently.
  A structured refusal in another slot, even only in the final list,
  discards a confirmed call. Incomplete replies also discard proposals.
- **[Private Responses windows](SDK.md#compact-a-live-responses-session).**
  Indexed deltas must fit their terminal message. Indexed nonempty
  text confirmations must name a message even without a part index.
  When supplied, check the exact part before tool release or replay,
  even if the combined answer is unchanged.
  A journal branch change stops replay and standalone dispatch, even
  if the owner's check succeeded. A model tool exclusion blocks
  application of retained calls or results, not settlement or custody.
  Standalone replay keeps items on both sides of the cut. Retained
  calls stay inert even when a matching tool is available.
  An unsupported standalone output item can leave observed usage
  but no confirmed receipt. Do not redispatch.
  A pending compaction method stays with the same Session, branch and
  model. A failed switch or a same-branch checkpoint keeps it.
  Workspace New refuses a selected JSONL Session without resetting
  its policy or creating a SQLite Session.
- **[Device consent](DEVICE-INFERENCE.md#3-finite-local-consent).** The
  resolved model must keep a cap within the grant. Worker startup checks
  the same grant before opening receipts. An explicit model tool refusal
  also blocks history-only input. Check required private context after
  reconstruction. Recheck local consent after each provider capability
  callback, before reservation. No ledger or wire changes.
- **Media follow-ups.** Messages and Gemini bind private tool context to
  attachment content and order, even without generation overrides.
  Gemini signatures cannot cross the bare and `models/` IDs, even
  when both are granted and resolve to the same URL.
  Two PNGs separated by text stay on the original message on both
  requests. Swapping them blocks replay before dispatch. Chat and
  Responses also distinguish identical user text across Turns:
  only the current attachment is sent, including on tool follow-ups.
- **[Strict final answers](../../crates/aw-providers/README.md#select-a-strict-final-answer).**
  `--output-schema` alone still requires Responses. For a memory-only
  Turn, add `--model-request '{"schema_protocol":"chat"}'` or the matching
  `messages`, `gemini` or `ollama` codec. The latter two require tools off
  and no tool history. All five passed loopback. Even a bare Responses
  schema requires request permission for `options` on the selected model.
  Only the final tool-free reply supplies the structured answer.
  An empty normal stop cannot reuse JSON from tool progress.
- **[Native Ollama images](../../crates/aw-providers/README.md#send-images-to-native-ollama).**
  Optional single caption, then ordered PNG/JPEG. CLI, tool follow-ups,
  private attachment recovery and changed-input refusals passed offline.
  A flat image fee cannot establish the input token split. The Cloud preset
  stays text-only; a local listing is not proof of model support.
- **[Gemini defaults](../../crates/aw-providers/README.md#choose-a-request-dialect).**
  A reset restores native thinking, not an explicit off switch. Local
  and admitted model denials apply even when no switch goes on the wire.
  Flash-Lite's inferred off cannot override a selected default-on observation.
- **[Metering](../../crates/aw-providers/README.md#meter-one-http-attempt).**
  The meter's name selects the rate card, not a name on the cache.
  Missing rates on a named card stay unknown even with shared prices.
  A model substitution keeps the requested quote and any reported
  charge, but rules out a total or comparison.
  Manual catalogs hide discovery prices, not saved overrides. Check
  quote freshness separately from the model's observation time.
  A picoUSD sum can overflow even when each line fits. Keep those
  lines, not a subtotal or comparison.
  At the winning prompt threshold compare exact picoUSD rates for
  the same units, not decimal spellings or rounded display amounts.
  An OpenRouter override without prices leaves the tariff unresolved.
  It is not a typed sparse override or an explicit zero.
  A missing time cannot change a band excluded by prompt size or
  displaced by a higher match.
  A cached-audio price can require a split even without a generic read
  rate. Unknown cache overlap is not a counter overrun. It blocks
  token pricing, not an independent fee per dispatched image.
  If cached text and audio account for every read, image and video
  tokens cannot overlap those reads. Check writes separately.
  Positive Gemini cache detail without total reads can still block
  a token subtotal. Use the live attempt, not raw counters alone.
  Chat, Responses and Gemini check each frame and reconcile split
  counts at delivery. Responses keeps earlier numeric counts in the
  reply and meter when the terminal event omits them. Totals bound
  missing parents without supplying billable quantities. Overflow in
  Messages input or Gemini output clears that sum, not independent
  observations. The unconfirmed attempt has no priced subtotal.
  Retain explicit counts from rejected Ollama terminal payloads and
  ordinary Messages refusal or context-limit stops. A recognized
  Messages stop can report usage with an unclosed block. Reject
  the reply; valid counts can yield a subtotal, not a confirmed total.
  A UTF-8 error or 32 MiB overrun in the same chunk preserves
  earlier complete events within the limit, not a successful reply
  or permission to run tools.
  The SDK's simple price projection omits generic writes on a card
  with a separate five-minute rate. The full tariff can price a known
  lifetime without a write total. Zero writes for one lifetime do not
  rule out writes overlapping media. Keep independent reads and fees.
  Messages adds writes to ordinary input. If a lifetime shows work
  but the write total is missing, inclusive input stays unknown.
  Chat reasoning deltas, unlike requested effort, can leave the
  ordinary output split unknown even alongside a provider error.
  That frame contributes no answer or calls. Gemini keeps candidate pricing
  separate: thought text without a count blocks only the total.
  Corrections replace known modalities. Stream loss does not establish
  zero thoughts or tool work. Invalid hosted-search containers block
  arithmetic without discarding observed counts or the answer.
  OpenRouter compares final executions and searches.
  Unpriced hosted work blocks a total, not reported credits. A
  conflicting credit report blocks comparison, not the estimate.
  Cache details or fewer misses than prompt tokens can reveal a
  missing read count. Hits plus misses bound media tokens without
  supplying a prompt count. Known uncached audio must fit in misses
  even without a read count. A generic cache rate alone is enough
  to require a split before pricing potentially cached audio.
  Later updates cannot erase a conflicting Ollama route or impossible
  breakdown, including Messages cache reads plus writes overflowing
  before ordinary input arrives. Check Gemini cache details against
  co-reported prompt modalities, including unknown labels. Retain
  numeric bounds, not labels. Keep answers and independent charges.
- **Separate approvals.** Production journals, settlement across restarts
  and live trials remain gated. For [A1 real use](../plans/harness-trial-foundations-2026-12-20/TODO.md#a1--usable-coding-path-first)
  get the owner's task, provider and spend authorization first.

- **Continue on `main`.** Work through meaningful batches. Update the owning
  TODO, verify and sign each phase. Report progress, then continue in order.
  Pushes, deployments and external policy changes require explicit approval.
  Preserve routing, provider and HP-6 work, `target/aw-daily/aw` and local edits.
  The separate `.agents/plans/ux/` subtree remains off limits.
- **Checkpoint.** Command Center can filter by machine and inspect an exact
  authorized branch on both surfaces. Esc can return to the invoking draft.
  Keep [Filter, On and explicit execution](../plans/session-workspace-ux/MACHINES.md#three-controls-that-must-not-be-confused)
  distinct. See the [executed checks](../plans/session-workspace-ux/TODO.md#tests-and-verification)
  before extending [native](WORKSPACE.md#native-surfaces) or
  [browser](BROWSER-WORKSPACE.md#workspace-navigation) behavior.
- **Verified local workflows.** Native Git can inspect a pinned branch or
  HEAD at the launch checkout. In Linux Files, **f** opens Touched;
  **c** checks observed edits independently of Git. For a partial check,
  select an unchecked edit and press **c** to prioritize it within 32 reads.
  Returning from Git or Sessions keeps completed launch Files selections.
  Focus an observed file and press **a** for its calls. Select a row in
  File Activity, Problems or All and press **b** when the owner is idle.
  This checks the whole turn's published local roots, not its output.
  **n** requests the next page; **Esc** restores the filter, tool and
  scroll position. In Subagents, use
  **Inspect Main** for a read-only view, not **Resume Main**.
  Browser restart distinguishes a saved write from current file evidence,
  even with identical bytes. Changed → Changes → Back retained focus at
  390 px. Native PTY and narrow no-colour checks passed.
- **Open UX gates.** [Owner review](../plans/session-workspace-ux/TODO.md#owner-review),
  [remaining checks](../plans/session-workspace-ux/TODO.md#tests-and-verification)
  and missing owner contracts remain open. Keep Workspace Job controls,
  waits, Fleet fan-out and cross-host effects disabled. The owner directed
  work to continue after `af5ced43`; this was not final UX acceptance.

## Main plans

Resume from the [active queue](../plans/TODO.md) and each owning TODO.
These checkpoints preserve context for [Codex / Pi work](../plans/harness-trial-foundations-2026-12-20/PARITY.md).

- **[A1 local build ready](BROWSER-WORKSPACE.md#use-aw-for-daily-coding).**
   Keep `target/aw-daily/aw` available. The combined Chrome repair passed
   with a local provider fixture. [Checks and limits](../plans/harness-trial-foundations-2026-12-20/TODO.md#tests-and-verification).
   Real use and follow-up with the chosen provider are open.
- **[A2 local trial profile passed](SDK.md#compare-two-native-revisions-without-activating-either).**
   `cargo run -j 2 --offline --locked -p aw-cli --example harness_trials`.
   Keep this fixed-host path usable without an editor. Read-only recovery,
   not live continuation.
- **[B offline H1–H5 passed](../plans/harness2-parity-2026-12-20/TODO.md).**
   [Run the invoice example](SDK.md#run-offline-invoice-trials) with
   `--harness2`. Installed native components, local decisions and provisional
   paired scores only. Cold observation retains controller references in
   process; no replay, live continuation or activation.
- **[Provider contracts](../plans/provider-contracts-2026-12-20/TODO.md).**
   [Scoped model settings](SDK.md#resolve-a-session-model-policy), local HTTP
   contracts, portable dialects, typed options, OpenRouter
   observations, scoped prices, [metering](SDK.md#meter-http-attempts)
   and [live compaction selection](SDK.md#choose-compaction-for-a-live-session).
   Profile defaults, local CLI and native menus; standalone Responses requires
   an SDK owner journal. [Per-request controls](SDK.md#override-one-request)
   apply to one live Turn only. [Snapshot admission](SDK.md#require-a-model-snapshot)
   is explicit and offline in the SDK and [full CLI](CLI.md#model-policy-and-discovery-scopes).
   Partial stream updates retain Messages cache counts and Gemini reasoning
   tokens. Use `Attempt::estimate()` for streamed usage: conflicting Gemini
   modality counts prevent a total. No durable private state.
- **[Pi and the wider plans](../plans/harness-trial-foundations-2026-12-20/PARITY.md#delivery-order).**
   The [installed TypeScript review package](../../examples/process-extension-ts/README.md#run-one-installed-review-package)
   passed on the real host, including reply loss after State commit,
   exact child restart and explicit reload together. A withdrawn Tool epoch
   is refused before launch and rechecked at publication. This covers
   child loss, not host-crash recovery.
   [Native live reload](SDK.md#reload-a-configured-live-abi-3-package)
   added locations under fresh authority. [Single-Actor drain](SDK.md#fence-a-package-used-by-one-durable-actor)
   checked a parked native Hook, detached Process, late Job reservation
   and outstanding worker claim. [Configured local withdrawal](SDK.md#withdraw-a-configured-live-abi-3-package)
   preserved State and the pending receipt across explicit reinstall
   without replay. [Shared local package](SDK.md#fence-a-package-shared-by-durable-actors):
   two original Actors on one Store blocked reload and withdrawal in both
   drain orders, even without registry pins. Known callback pins block
   launch; publication rechecks after describe. [Exact restart](SDK.md#restart-one-retired-abi-3-member-set)
   after shared loss required Job settlement and release of a weak Action
   reference. The uncertain Action was not replayed. Guarded replacement
   now keeps the original Services across generations without rebinding.
   [Chrome coding and recovery](../plans/harness-trial-foundations-2026-12-20/TODO.md#tests-and-verification)
   passed on the rebuilt debug binary.
   [HP-6 limits](../plans/harness-trial-foundations-2026-12-20/TODO.md#pi-host-integration):
   explicit host inventory only. Remote maintenance, operation recovery,
   foreign compatibility, H6 and external comparisons are separate.

Change related APIs together. Temporary in-tree breakage is fine during a
sweep; preserve the working user build, repair affected callers together
and verify before handoff. Never weaken authority, disclosure or recovery.
Record results in the owning TODO. Local checks are not user adoption,
a quality comparison or permission to activate a candidate.

§10.4, automatic promotion, external effects and
publication remain separately gated. The checkpoints below are historical.

## Prior checkpoint — DL-200 R6, 19 December 2026 (L5)

**43/43 checked for the approved local scope.** See the
[live checklist](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md)
and [master §10.3](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-10.md#103-following-priority--dl-200-r6).
The DL-200 series follows `d2ba4427`. The live checklist distinguishes
initial qualification from the subsequent cleanup checks.

- **Phases 5–6:** [Linux ABI 3 Sandbox](SDK.md#run-an-abi-3-extension-in-a-linux-sandbox)
  passed discovery, callback and restart using the existing Bubblewrap plan
  and Process owner. Rust host opt-in only; no trusted-host fallback.
- **Final Linux checks:** 3,223 Rust tests and 12 doctests passed, including
  both v54 cutovers and the recovery override; 24 ignored. All 171 Node
  and 8 release-output tests passed. Native and portable x86_64 Nix packages
  ran the stock owner-copy workflow. No signing or release. See the live
  checklist for earlier ABI 3/State/Handler/View, Deno and reduced CLI checks.
- **[Dotlink candidate check](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md#dotlink-candidate-check):**
  the corrected consumer passed on its original pin and against this AW
  checkout. Both AW client tests passed. No repin or publication.
  Retain v54 delivery, replay and disclosure consumers.
- **Phase 3:** checkpoint retirement stays source-Agent Manage only.
  Project-wide retirement is deferred. After restart, armed or legacy claims
  stay blocked unless an operator [confirms quiescence](CLI.md#release-one-abandoned-process-layout)
  for one exact Job node. Automatic release needs separate launcher proof. The wider
  harness and §10.4 stay paused; 017 mount/config-v13 stays frozen.
- **Continuity:** the general continuation loop was cleared by request.
  For long jobs, check actual exit status and output, not just a wake receipt.

**Current local implementation.** Async native hosts and standalone
ABI 3 Actions use the v78 State owner and typed key. The [Action SDK](SDK.md#release-one-state-key-to-a-process-action)
exposes the same scoped State CAS to TypeScript and JavaScript. State
reads now recheck disclosure authority after the native value codec.
[Bound Process Agent Views](SDK.md#include-process-views-in-a-bound-agent-read)
recheck origin and target View at release and return without rebuilding
the authorized snapshot. [Native Agent Views](SDK.md#enrich-exact-agent-and-job-reads)
use the same checks, plus the original work audience for rich inspection.
SQLite v79 adds exact Group and Sandbox Handler placement. SQLite v80 enables [exact metadata subscriptions](SDK.md#subscribe-an-agent-to-metadata-changes)
through the original EventInput with source provenance and audience checks.
[Saved prompt lookup](LOCAL-PROTOCOL.md#migrate-a-saved-prompt-locator-for-lookup)
can migrate a verified v1 locator to the original canonical Agent even
without a saved view selected. [Explicit resume](LOCAL-PROTOCOL.md#explicit-recovery-of-an-unstarted-saved-text-input)
accepts the migrated locator under the original admission fence. [Exact
observation](LOCAL-PROTOCOL.md#observe-through-the-saved-locator) uses the
same locator and does not follow a live run on a replaced instance.
[Attached `/open AGENT_REF`](CLI.md#inspect-an-attached-agents-history)
explicitly selects the shared idle view through the original startup
pin and view revision. [Canonical prompt submission](LOCAL-PROTOCOL.md#submit-and-observe-an-exact-prompt)
uses the existing selected Actor and fingerprint; it neither selects an
Agent nor creates a Session. Interactive `/recover` and batch
[`--attach-status`](LOCAL-PROTOCOL.md#migrate-a-saved-prompt-locator-for-lookup)
read the exact receipt without following its run number.

**Phase 3 logical Sandbox quiescence.** The Store checks sharing Sessions
and lexical layout aliases. Unix live worker pins use indexed lookups of
both lexical paths in the owner's temp table. Durable Process claims keep
the original path keys; active Runs and hazards keep their existing fences.
The migrated close fixture still requires both sharing pins to drop but
not an unrelated pin. See the live TODO for checks.
Close, capture, derivation and managed changes also check original Actor
Input and Control custody before a Run exists or after it ends. A pending
Queue item alone does not block. Closing a source Sandbox also checks live
Agents on those paths.
Linux observers and routed direct/finite native workers hold the layout
through actual worker exit, not just logical cancellation. Direct native
Tools and finite native Graphs share the guard and check the configured
root. Graphs check before footprint reads and again under the original
finite Job owner before starting each worker.
Configured foreground and background shells and Graph shell nodes use
only the original Job executor; the unused standalone fallback is gone.
31 adapter and three routed Jobs tests passed, including foreground cwd,
bounded stdin/output, cancellation and closed-policy no-start.
Routed ambient shell nodes, including best-effort Jobs, check and pin the
configured root before cwd and footprint preparation. Native and shell
nodes check the original finite reservation and writer at local pin
admission. The existing disk fixture refused a pin after failback and
admitted a fresh Job's pin, which blocked alias close. Nine Store, one
adapter and three routed Jobs tests passed. The shell transfers the same
local pin via the spawn lane into the managed Process through teardown. A live Process
blocked an otherwise idle alias close between Turns; close succeeded
after settlement. Three Jobs integrations, 16 Process and 44 adapter tests
passed; the live test passed again with an original pipe handoff check.
Only `ClosedDescendants` durably arms both layout claims before launch.
Unsupported containment now rejects the prepared command before arming,
preserving exact unarmed recovery. A routed closed Process cannot start
without a claim from the original router. The shell fixture verified a
known no-start skip before the backend when that route had no custodian.
Seven adapter, one Store and two routed Jobs tests passed. Arming now
rechecks the original writer in the same transaction. A failback epoch
refused arming; the untouched claim continued to
block close until the original runner reported no start. Six Store, one
adapter and two routed Jobs tests passed. The exclusive Store owner can
release an exact unarmed reservation after restart, without replay or an OS
probe. For an armed or older claim the original Actor must independently
exclude surviving workers before using the manual override. Local finite shells
revalidate the original Tool grant under the publication lock at spawn, after
Job Start. The spawn lane checks
cancellation and deadline even without an authority fence; the Linux lane
also rechecks whether its caller is still waiting. Initial shell stdin
now yields to the original execution deadline, cancellation, or Tool
revocation. The managed wait still stops and reaps; partial input is not
replayed. A stalled-write check, the existing live shell cases, and two
routed Jobs passed (32 adapter tests). Interactive input channel EOF closes
stdin once after queued writes and stops polling the closed channel, leaving
normal exit, cancellation and deadline with the original Process. The real
EOF regression, five Send cases, the initial-input case and the routed
between-Turns custody test passed (17 Process, six adapter, one Jobs).
Tokio spawn I/O can fail after child creation and still retains durable
Process custody.
Best-effort descendants beyond managed teardown and other ambient Tool
lifetimes remain outside the verified fence.
File observers check the configured root before probing, arming or
reattaching. A mismatched runtime cannot resume the waiting Job.
Publishing an already-materialized SourceSet cannot convert an open or
previously used ambient layout into a source-only Sandbox. Effectful restore,
creation and derivation also reject prior ambient Session paths after close.
Existing factual release still permits reuse of a closed source layout.
Capture, parent derivation, source effect preparation, source changes and
physical cleanup check prior Session use, excluding only the original
Sandbox's exact binding. Direct execution checks prior use at handle
creation. Equivalent path spellings count; release facts and persisted
custody keys still use the exact recorded paths. Ambient selection and
legacy Session execution also fence lexical aliases of source-bearing and
open held-empty layouts. A new empty Sandbox cannot interpose on either
path of an open source owner. Source construction, capture, binding
changes, named execution and closed cleanup refuse an equivalent unused
open Sandbox. Closed source custody continues to fence both
paths; cleanup also checks exact backing identity and lexical aliases with
managed provenance. Physical aliases still need host proof.
Finite layout admission and Process arming also require the original Job
reservation to remain runnable. Unpublished release or the terminal Event
watermark prevents new work but cannot release a claim. Nine Store,
one adapter and three routed Jobs tests passed locked/offline.
Live closed containment and automatic restart release of armed claims
remain separate backend qualifications.
Checkpoint retirement checks only the original restore receipts for that
checkpoint, including task-only restores. A missing driver cannot remove
the pin, and unrelated retirement does not call it. Physical retention
cleanup keeps separate approval and proof. Six Store tests and the real
Git Host recovery test passed locked/offline.
Startup validates retained artifacts against one immutable SourceDriver
version, then fences the diagnostic commit at that exact driver-leaf
revision. Unrelated leaves do not invalidate the batch. Diagnostics and
managed materialization checks share the borrowed validator; no writer
lock is held during validation. Two Core, 13 Store and one real Git
Host recovery test passed locked/offline. This is not live source authority.
Named-source attachment and release, checkpoint capture and restore, and
standalone Sandbox baseline and derivation now validate retained sources
outside SQLite. The final Store check still fences the original authority,
keys and recorded custody; required provider guards remain held through
publication. The standalone fixture recovered and published the original
baseline without replanning. The latest affected gate passed: nine Store
unit tests (both v54 cutovers), the real Git Host lifecycle, eight legacy
Queue/pause integrations, strict Store Clippy and format/diff. See the live
TODO for details; this does not qualify physical release.

**Phase 6 executable offers and activation.** Action-only install, mixed
install and restart share one ABI 3 publication path. One original connection
is checked before and after staging, not once per Action or Handler. Observed
retirement aborts publication; inert-only offers have no liveness gate. The
Action-only retirement fixture passed. Mixed restart checks exact inert
and executable keys at one root revision before launching a candidate.
The existing Node fixture refused a same-name Event replacement before
validating the launcher. Install and restart now check the whole offer
before compiling child-supplied schemas. An extra Action with an invalid
schema was refused by selection; explicitly selecting it still failed
schema compilation. 35 extension and 9 Host Handler tests passed
locked/offline with Node 24.
Handler attachment, poll and ACK check the selected connection at active
Store commit, not before the Store can classify the result. The real
Process fixture refused active delivery after retirement, then recorded
durable lag when the selected Project was archived. Retirement cannot
advance a receipt or mask factual lag; suspension did not clear the lag.
Three Store and nine real Process Handler tests passed with Node 24.
Process Handlers also share the Action typed return decoder. A mismatched
schema refuses dispatch; a schema-valid return that fails Rust decoding
retires the connection without advancing either Handler receipt. The
existing two-Handler fixture preserved both receipts on reattachment.
35 extension and nine Host Handler tests passed locked/offline with Node 24.
The shared transport checks the original leader at dispatch after preparation.
Availability retires positively observed idle poison or exit and wakes the
same supervisor; busy and observation errors are not loss evidence. The
last reply and unused request ID were preserved. ABI 3 borrows the checked
request for reply correlation without revalidating the original payload.
Cancellation ready before dispatch leaves the peer and ID intact; in-flight
cancellation still retires the peer. Three wire, 35 extension and nine Host
Handler tests passed locked/offline with Node 24. No new ports, automatic
activation, replay or durable State change.
ABI 3 install and restart now recheck the whole provisional peer at the
original registry commit, after validation and the exact-base comparison.
A stale stage skips the check; retirement publishes nothing and teardown
runs outside the writer lock. Three Core, 35 extension and nine Host
Handler tests passed locked/offline. Readiness is not a lease.

**Local qualification complete.** The [live TODO](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md)
records scope and independent gates. Keep the wider harness and §10.4 paused.

- **Previous published baseline:** signed merge [`736285e0`](https://github.com/abird-ai/aw/commit/736285e082ce044e6e432c1c06656961e73f9e56).
  All 19 outgoing signatures verified then; local `main`, `origin/main` and
  GitHub matched. The current checkpoint builds on that baseline.
- **Checkout:** at handoff, signed L5 `main` and cached `origin/main` both
  resolved to `d2ba4427`; no fetch or remote check. The latest work is in the
  working tree, with nothing staged. Recheck and preserve all existing edits.
  Keep the coordinator queue and reserved UX lane untouched. Scope Git checks:
  `-- . ':(exclude).agents/plans/ux' ':(exclude).agents/plans/ux/**'`.
  No subagents, extra worktrees, staging, commits, sync, push, repin or
  external actions without fresh authorization.
- **Earlier gates:** #186 at `297f651f` and the #185 Linux run are complete.
  Group creation and security-epoch wakes are published.
  #46 closed configured Sandbox/checkpoint replay and original-writer
  admission, **not Phase 3**. See [SDK](SDK.md#restore-a-versioned-git-baseline)
  and [CLI](CLI.md#close-a-sandbox). All 12 focused Git/stdio/Host/Store
  fixtures and scoped formatting/diff passed.
- **Phase 7:** the native bounded Event scheduler now pins the selected
  rule and recipient writer, like attached wake recovery. The epoch-free
  scheduler entry point is gone; the translated v54 and separately authorized
  directory-watch paths remain.
  System and custom Event publication share one atomic source
  revision reservation. Only old-writer fixtures advance both books; the
  migration still checks their alignment. Finite/clock first-transition
  fences remain. Reused v54 tests reached
  SQLite's signed revision limit without wrap or a changed cutover.
  22 Store and three CLI tests passed locked/offline.
  The Queue owner now selects one fact for exact reads: current for owner
  metadata and Send replay, original for v54 overlap. Custody decisions
  and payload protection are unchanged. Seventeen Store and two CLI
  tests passed locked/offline.
  Original/current Queue custody now lives in the Queue owner, not the
  timestamped Send projection. Initial tasks, staged Followup, trials and
  cancellation use the same branch-bound read. Send creation time and
  proof survive edits and reconnect; update time follows the current fact.
  Seventeen Store, two CLI and three MCP Task tests passed locked/offline.
  Only live rules translate; a stale native cursor skips the
  legacy interval. Accepted Input manifests constrain audience expansion
  independently of the sealed history boundary. The v54 decoder and wake
  receipts still have live consumers. No schema change or history rewrite.
  42 focused Store tests passed including v44 and both v53 disk migrations.
  Five focused tests passed for Queue discard and reopen. A separately built
  v53 Store producer (`8fc29093`) also wrote the database through the old
  owners. The current Store kept the accepted Input, bridged only the
  pending revision, preserved its discard across reopen and admitted one
  new native Input. A fresh v53 Store from that writer also migrated
  directly through the current native Linux CLI (v77). `aw agent get` kept
  the original Agent; two tool-free stdio attachments returned the same
  accepted Input and Queue receipts. Only revision 2 was bridged.
  That receipt-only probe did not dispatch a wake or downgrade the schema.
  Separately, the stock v53 Linux CLI (`8fc29093`) imported one Turn and wrote
  its Session title on disposable State. The v78 CLI opened and migrated it.
  The old CLI refused both Show and Title against v78 at the schema gate;
  a cold v78 open kept the Session, branch head, title and Turn. This checks
  private CLI access, not old wake dispatch or cross-repo qualification.
  Removed the unused all-modes compatibility inspection API. Live recovery
  still filters Queue work against original custody and dispositions; stored
  hints and history are intact. Native and translated EventInput projection
  now share one readiness type and Queue write. Fresh projection checks the
  exact unbound original Input, refusing older overlapping Queue custody before
  minting a receipt. The translated payload and historical hints are unchanged.
  Three Store cutover and two CLI wake/causal tests passed.
  Translated recovery now selects only the exact open Agent for its Session
  owner, reading accepted Input and Queue custody in one snapshot. The v54
  fixture refused a non-owner and returned no readiness once close was
  admitted, without rewriting accepted Inputs. Five Store and two CLI
  recovery tests passed. Historical overlap checks remain in the Queue write.
  Live wake reconciliation requires the original recipient writer epoch.
  The unbound wake entry points are retired. Offline catch-up via the wake
  path requires an exact live translation; it does not project Queue work.
  Seven Store and three CLI tests passed. The lower Store scheduler, v54
  decoder, one-shot receipts and independent file-watch admission remain.
  The public epoch-free native readiness reader is gone. Native and
  translated readiness check the attached writer in the same snapshot
  as accepted Inputs. Stale one-shot and translated readiness were
  refused; the original epoch still recovered the receipts. Seven Store
  and three CLI tests passed.
  The live driver’s existing reconciliation pass now also retries accepted
  translated Queue work after the native scan, even when that scan fails.
  It does not reaccept the Event or interpret historical control hints.
  Three Store and three CLI tests passed. The existing v54 disk fixture
  now also completes one provider-free Store Turn: original unresolved
  Input blocks the bridge until explicit inspection, then the bridge
  binds once and its queue settlement survives reopen. Three Store tests
  passed. The current native CLI then drained the migrated fixture through
  standalone MCP Work: exactly one loopback fixture inference and one
  attached Turn bound to the original bridge. A cold second Work attachment
  did not dispatch again. This is runtime evidence on migrated fixture
  State, not historical CLI execution or downstream qualification.
  Generic Event subscriptions use selection only; the original keyed Store
  write installs the grant with the changed rule. The old pre-issued
  subscription API is gone. Source and finite Job constructor grants and
  existing subscriptions retain their authority. Nine focused tests passed
  across Host replay, Store migration/source recovery and CLI wake recovery.
  The Queue now requires the exact accepted EventInput sender and payload
  at admission and claim. Generic enqueue cannot take its identity, and
  owner edit cannot replace its contents. Pending discard and historical
  receipts are unchanged. Seven focused Store and CLI tests passed.
  Finite wakes and direct-parent sends reserve, claim and discard delegated
  capacity in the original Queue transactions. Claim binds the exact child
  branch and Turn; a missing reservation leaves an older item Pending and
  discardable. Ordinary and prepared Queue admission now refuse fresh
  `jc_` IDs. The causal CLI fixture reused the exact refused ID through
  the continuation path and replayed `Deleted` without rearming it.
  Four Store and three CLI tests passed, including v54 migration and
  prepared follow-up recovery. Removed six superseded Agent/Turn child
  listing hooks from the Rust router. The observed page and proof hooks
  preserve the original writer and lookahead; Store paging and wire cursors
  are unchanged. 18 adapter and 24 CLI Jobs tests passed (three opt-ins
  skipped). Local finite rows and anchors now share the original writer-aware
  `finite_list_scope` proof; the separate row hook is gone. 20 adapter, one
  CLI library and six routed Jobs tests passed. Removed the ref-only mixed
  root callback: the original draft supplies producer identities, lookahead
  and final Store proof. Local finite-only listing remains available.
  Seven adapter, one CLI library and four routed Jobs tests passed.
  The Store's ref-only `JobRootPager::page` is gone too. Mixed cursor
  listings now use draft selection and final proof; lower exposure seeks
  are unchanged. 18 Store and three routed CLI tests passed. Further
  cleanup and cross-repo qualification remain open.
- **Phase 4:** both Jobs rows closed locally. Native `rev` returns compact
  status on owner change, including a running Process control reservation.
  Turn and node refs observe their Agent and Graph respectively. No-`rev`
  settlement and snapshot `after` remain distinct. See the live TODO for checks.
- **Phase 3:** [native Turn recovery](CLI.md#recover-an-interrupted-native-turn)
  now reconciles direct effects alongside marked foreground native Graphs.
  The two-root Git crash fixture retained both fences until exact recovery,
  inspected the original Input and Queue, and ran only the next Input.
  Process-capable constructors stay outside the native route.
- **Phase 3 native layout:** installed routers must return the original
  layout pin for ambient Tool or Graph preflight and finite execution.
  A missing configured root is not an unrouted fallback. 358 adapter and
  three routed Jobs tests passed, including no-start and between-Turns
  custody. No new containment or permanent-release evidence.
- **Phase 3 driver retirement:** removal and dependency-free replacement
  refuse on the first retained artifact without a driver callback. Exact
  compatible upgrade, diagnostics and unresolved-mutation custody keep
  their original checks. Three Store tests and the real Git recovery test
  passed locked/offline.
- **Phase 3 Process:** [fixed Process dispatch](SDK.md#run-a-fixed-process-on-named-git-sources)
  covers Process-only, mixed and Graph work over two named Git roots.
  Fresh recovery checks the read-only sibling as well as the writable
  checkout. Five focused tests passed. Not a general shell policy.
- **Phase 3 recovery:** [Git resume](SDK.md#restore-a-versioned-git-baseline)
  checks publication eligibility before physical approval; six earlier
  tests covered writer transfer and lower limits. Prepared checkpoint restore,
  standalone Sandbox baseline creation and derivation reserve the destination
  root and working directory with the source claim before materialization.
  New Unix claims, including first-source attachment to an empty Sandbox,
  fence lexical variants before publication.
  Both paths stay claimed through restart, failed publication and uncertain
  cleanup. Older receipts keep their original keys and exact layout digest.
  Only original publication or proven abandonment releases the claim.
  No ambient conversion or permission to retry unknown effects.
- **Phase 3 history:** [taskless import](CLI.md#import-checkpoint-history-into-an-empty-sandbox)
  between one owner's Projects in the same Domain can inherit a View-only
  direct ACL or take an exact independently approved list of View grants.
  Five focused tests passed for the explicit ACL, including replay after
  source ACL withdrawal without the root and refusal with different approval.
  The existing publication recheck still refuses stronger inherited grants.
  No source sharing or task admission.
- **Phase 3 Vault:** [maintenance](CLI.md#maintain-vault-bindings-without-a-provider)
  permits redacted reads, receipt replay and withdrawal without loading a
  provider. A live Process could not use a replacement grant. All ten
  focused tests passed after isolating the fixture's router slots.
  Production dispatch needs a reviewed consumer and containment policy.
- **Phase 3 retention:** [live Git verification](CLI.md#verify-a-live-git-checkpoint)
  reports missing refs and objects under captured-restore approval.
  Retirement during inspection blocks disclosure. No candidate or repair.
  Locked/offline Linux: 8/8 focused tests passed. Scoped fmt/diff passed.
  Further physical cleanup needs exact ownership and a quiescence proof;
  no ambient conversion or Project retention issuance.
- **Phases 5–6:** [scoped Process gates](SDK.md#bind-abi-3-tools-agent-gates-and-views-from-a-rust-host)
  inspect one explicitly released Tool view. Prompt narrowing needs a
  matching second permit. The original Agent checked live grants before
  and after revocation. 17 Rust and 18 Node tests passed, plus offline
  Deno checks. No execution grant.
- **Phases 5–6 restart:** [mixed offers](SDK.md#restart-one-retired-abi-3-member-set)
  keep the original inert keys. The Node fixture replaced Action and
  status together, then refused a same-version Event substitution. Ten
  tests and the lean extension check passed. A rejected update may
  already have started and described a candidate.
- **Phases 5–6 [typed Action results](SDK.md#invoke-a-pinned-abi-3-action):**
  JavaScript and TypeScript share a synchronous result parser. Rust checks
  the exact schema before dispatch and decodes before releasing the Process.
  Text and structured summaries resumed at the same Event, not identical
  cursor bytes. 13 Rust and 19 Node passed after fixes; Deno and lean
  extension checks passed.
- **Phases 5–6 [Action help](SDK.md#complete-a-native-action-without-invoking-it):**
  exact handles and UI bindings inspect up to 32 inert presets. Reinstalling
  an identical choice does not revive it. Selection grants no Agent edit.
  Nine focused tests passed, plus three headless reruns.
- **Phases 5–6 [Action Input](SDK.md#submit-one-agent-input-from-a-native-action):**
  one approved text uses the original current-Agent Send. The immutable
  fingerprint verifies the supplied Action, version, caller and request
  after restore, without loading the Extension. No callback receipt or
  automatic retry. Five tests passed plus two affected reruns.
- **Phase 7 [Actor receipts](SDK.md#inspect-a-bound-actor-receipt):**
  one public projection across Rust, stdio and MachineLink. Bound lists
  filter a single read. 16 focused tests passed, including cold stdio
  and cross-site refusal. Signed peer dispatch was not exercised.
  [Versioned prompt lookup](LOCAL-PROTOCOL.md#migrate-a-saved-prompt-locator-for-lookup)
  verifies and returns the original canonical Agent. Explicit saved-prompt
  resume and exact live Follow use that locator with the original fences.
- **Phase 3 [offline source reconciliation](CLI.md#reconcile-a-process-capable-source-turn):**
  `source-turn-reconcile` selects the existing Process-capable owner.
  Four tests passed: Process custody at the cold Store, native Runs
  via both commands, CLI parsing. No launch or physical authority.
  [source-process-release](CLI.md#release-a-recorded-source-process)
  delegates one claim to the [recorded-only Store method](SDK.md#release-a-recorded-process-effect).
  No inspector or ambient layout release. Run disposition stays separate.
- **Phase 7 [local discovery](CLI.md#discover-local-agents):** the full
  CLI and inline UI now use canonical Project and Agent refs. Twelve
  focused tests passed after correcting a fixture: a frozen Agent
  handle may match a branch handle, not a separate recovery coordinate.
  [Attached ancestry inspection](CLI.md#inspect-an-attached-agents-history)
  now selects the exact canonical Agent without changing the live view.
  Keep legacy recovery locators distinct.
- **Phase 7 [SQLite titles](CLI.md#rename-a-local-agent):** manual and
  generated edits use the original Agent revision and writer. A
  concurrent rename preserved the mock provider receipt and rejected
  stale publication. 19 focused and two minimal tests passed.
- **Phase 7 [Agent change Events](SDK.md#observe-agent-changes):** direct ACL and staged
  Input changes now publish once in the owner transaction. 24 focused
  tests passed, including replay, revocation and cutover.
- **Phase 7 [group Events](SDK.md#observe-a-group-membership-change):**
  exact Principal reads use current Domain metadata authority. 20 focused
  tests passed. v79 and v80 reuse it for Handlers and durable subscriptions.
- **Phase 7 [Principal and group discovery](CLI.md#inspect-principals-and-groups):**
  exact Domain reads and bounded pages keep rosters owner/admin only.
  14 focused tests passed, including the offline executable.
- **Phase 7 [Domain and Project metadata](CLI.md#inspect-domains-and-projects):**
  bounded Domain discovery, exact reads and caller Principal filtering
  preserve administrative clients. 12 focused tests passed.
- **Phase 7 [bound metadata](SDK.md#read-metadata-from-a-bound-agent):**
  Host reads check origin View and target authority together. Shared
  request limits and offline access remain independent. 9 tests passed.
- **Phases 5–6 [native metadata Views](SDK.md#include-optional-native-views):**
  exact approvals release authorized snapshots after Store unlock.
  One failing View does not hide its siblings. 8 focused tests and
  lean Core passed.
- **Phase 7 [Agent summaries](SDK.md#inspect-staged-inputs-and-work):**
  exact Rust and local CLI reads can include staged counts and private
  Job activity under separate disclosure checks. 12 focused tests passed.
- **Phase 7 [Agent access and audience](SDK.md#inspect-an-agents-audience):**
  Manage exposes grants, not private group membership. The active viewer
  count requires access to every roster. 13 focused tests passed.
- **Phase 7 [admission and close Events](SDK.md#observe-agent-changes):**
  Real transitions publish once. Delegated close retains parent
  causality; recovery invents no actor. 21 focused tests passed.
- **Phase 7 [local Agent startup](CLI.md#start-a-local-agent-by-ref):**
  Full local, stdio and owner startup select an existing SQLite Agent
  under original owner and writer checks. 20 focused tests passed.
- **Phase 7 [standalone MCP](CLI.md#serve-an-existing-agent-over-mcp):**
  Explicit profiles bind one existing Agent. Canonical Inspect reads
  receipts without registering a live Actor. 21 Rust tests and both
  lost/delivered reply fixtures passed.
- **Phase 7 [offline Agent management](CLI.md#change-admission-or-access-offline):**
  Exact admission and direct ACL changes require Manage, writer and
  revision. 16 focused tests passed, including opaque self-revocation,
  unchanged Pending Inputs and independent legacy pause release.
- **Phase 7 [group management](CLI.md#manage-local-groups):**
  Exact create, rename, roster replacement and deletion share Domain
  authority and original receipts. Selected HistoryGrants can outlive
  direct ACLs and block deletion. 17 focused tests passed.
- **Phase 7 [staged Agent Inputs](CLI.md#edit-staged-agent-inputs):**
  Local listing, batch add, edit/reorder and selected deletion use
  original custody and receipts. Bound edits check the origin epoch.
  No offline Send or redundant local Queue editor. 21 tests passed,
  including live delivery and recovery.
- **Phases 5–6 [Agent and Job Views](SDK.md#enrich-exact-agent-and-job-reads):**
  Exact reads retain the original disclosure and comparison owners.
  Plain Agent get now also hides a source-restricted active Turn.
  19 focused tests and lean Core passed.
- **Phases 3 and 5 [Checkpoint and Sandbox reads](SDK.md#inspect-checkpoints-and-sandboxes):**
  Bound Host and stdio reads recheck origin and resource access.
  Native Views receive public fields only. Independent stdio approvals
  remain separate. 14 focused tests and service-only Host passed.
- **Phase 5 [bound typed Event reads](SDK.md#read-typed-events-from-a-bound-agent):**
  Immediate pages and waits share one origin- and schema-bound checkpoint
  scope. Revocation stops the wait; reads never ACK a Handler. 16 focused
  tests and service-only Host passed.
- **Phase 5 [keyed native Event publication](SDK.md#publish-a-typed-event-from-a-bound-agent):**
  Publish as the bound idle Agent only. Exact retries return the same
  Event ID without a second wake. Inspect the original operation without
  the codec after loss. 12 focused tests and service-only Host passed.
- **Phases 3 and 5 [bound Vault maintenance](SDK.md#inspect-and-withdraw-vault-bindings):**
  Current Manage and a separate guard protect redacted reads. Native
  and stdio withdrawal share the original writer fence and receipts.
  7 provider-free tests and service-only Host passed. No live grant trial.
- **Phase 7 [live Event catch-up](SDK.md#migrating-older-model-tools):**
  Live and translated scans stop at the observed tail. A partial page
  no longer repeats a Pending signal in one pass. A later pass can
  recover the same ID. 16 focused tests passed, including both cutovers.
- **Phase 3 [logical Checkpoints and Sandbox close](SDK.md#create-or-retire-a-checkpoint-and-close-a-sandbox):**
  Rust Host and stdio share the Store's creation, retirement and close
  receipts. Losing origin View withholds replay even when the target
  remains manageable. 15 focused tests and service-only Host passed.
- **Phases 5–6 [attached EventHandlers](SDK.md#poll-and-acknowledge-an-attached-handler):**
  Native and Process poll/ACK require the selected registration and
  original activation. A stale executor cannot advance the receipt.
  16 focused tests and lean Process Handler Host passed.
- **Phases 5–6 [bound Process Agent Views](SDK.md#include-process-views-in-a-bound-agent-read):**
  The caller's public Agent snapshot precedes independent Process
  release. 11 focused tests passed, including Node; service-only Host
  still excludes the Process adapter.
- **Phases 3 and 7 [Sandbox changes](SDK.md#observe-sandbox-changes):**
  Binding changes, settled writes, close and retained release publish
  on the Sandbox, not sharing Agents. 19 focused tests and service-only
  Host passed. SQLite v79 adds exact Sandbox and Group Handlers;
  Agent Input delivery remains separate.
- **Phases 3 and 7 [Agent creation](SDK.md#creation-after-writer-transfer):**
  Original Actor and destination writers fence task preparation and
  publication. A retained receipt cannot authorize worker registration.
  19 focused tests and service-only Host passed, including lost replies,
  writer transfer away and back, and origin revocation during activation.
- **Phase 7 [Input dispatch](SDK.md#send-after-a-writer-transfer):**
  Direct and staged Send retain the origin Actor epoch and independent
  recipient writer through Queue or steer admission. Exact replay stays
  factual. 21 focused tests and service-only Host passed, including
  failback on each side, replacement Actor and uncertain withdrawal.
- **Phase 7 [Event mutations](SDK.md#event-mutations-after-a-writer-transfer):**
  Fresh publication and subscription changes fence the original writers.
  Automatic grants commit with changed rules. Receipt replay does not
  wake a recipient or rearm a rule. 23 focused tests and service-only
  Host passed, including independent transfers and rollback.
- **Phase 7 [exact Turn cancellation](SDK.md#cancel-an-exact-turn-after-a-writer-transfer):**
  Original caller and target writers fence fresh cancellation. A lost
  handoff leaves Prepared for inspection; a receipt cannot authorize
  another signal. 22 focused tests and service-only Host passed.
- **Phase 7 [Agent close](SDK.md#finish-an-agent-close):** only this branch's
  Pending Inputs retire. A replacement controller cannot receive
  the original signal. Interrupted delegation stays `closing`; unresolved
  Actor Inputs or source claims block terminal publication. 30 distinct
  tests and service-only Host passed after the affected rerun.
- **Scope:** physical recovery and cleanup approvals are independent of
  logical Sandbox ownership and checkpoint retirement. The approved
  [State cut](SDK.md#keep-durable-state-for-one-agent-in-a-native-host)
  uses SQLite v78; the [scoped Action port](SDK.md#release-one-state-key-to-a-process-action)
  does not add a schema or authorize other invocation sites. Exact metadata
  Handlers (v79) and Agent Inputs (v80) share source visibility; only
  subscriptions must authorize the recipient audience. Retain live v54
  consumers as required by §26.7.
- **Phase 7 [same-Turn control](SDK.md#recover-a-same-turn-steer-or-interrupt):**
  The Runtime exposes a staged update only after Send commits. After
  writer transfer, journal evidence can settle one acceptance without
  settling an unproven sibling. Unknown stays unchanged. 20 distinct
  focused tests and service-only Host passed.
- **Phase 7 [finite Job controls](SDK.md#keep-finite-controls-on-the-original-owner):**
  Stale Actor writers cannot submit input or cancel a replacement Job.
  Model stdin checks the original shell in the final Actor authorization.
  Deferred approval cannot cross Store reopen or writer transfer.
  25 focused tests and service-only Host passed, including lost replies.
- **Phase 7 [durable source Jobs](SDK.md#close-an-agent-with-waiting-source-jobs):**
  Authorized close cancels the Agent’s waiting alarms and file watches
  with their terminal Events. Restart alone fences delivery but cannot
  certify settlement. 23 focused tests and service-only Host passed.
- **Phase 3 investigation (§§18, 25.4):** start in `crates/aw-store/src/`
  at `sandbox_owner.rs::{require_layout_quiescent_in,require_close_quiescent_in}`.
  Compare replace, derive, capture and close across all sharing Sessions
  and legacy roots. Trace `source_barrier.rs`, `sandbox_owner/effects/journal.rs`,
  `job_exposure.rs` and the CLI’s `src/agent_jobs/file_watches.rs` before changing code.
  Finite native worker and file observer guards are process-local under the
  exclusive Store owner. Preserve branch-local close and sibling custody.
  Keep persisted source-aware Process claims until their exact release.
  For explicit legacy closed-scope custody, trace `sandbox_owner/layout_process.rs`
  and `JobHost::execute_shell_node`. Linux `DirectScope` refuses
  `ClosedDescendants` and the L5 service cgroup is not writable. Native
  Windows proof is unverified. The default restart path accepts only exact
  unarmed claims. Operator confirmation cannot disambiguate a generation
  or override a mixed claim; a dead PID or Job/Run status is not proof.
- **Phase 3 named-source validation:** trusted approval reads, grant publication
  and preflight validate drivers outside SQLite and recheck exact authority and
  bindings before releasing or committing. The effect transaction and recovery
  checks are unchanged. No new grant or physical release proof.
- **Validation:** the live checklist owns the Linux Rust, SDK, stock-owner,
  native Nix and portable musl results and their exact scopes. Reuse the
  [candidate sweep](BUILD-STATUS.md#validate-the-current-candidate) for
  affected coverage, serialize Cargo through rustdoc, and isolate synthetic
  Git settings. Local dotlink integration is separate from hosted CI.

**Historical below:** the 14 December “Resume here” instructions, including
the commit and rerun steps for #186/#185, are superseded.

## Resume here — DL-200, 14 December 2026, 17:48 L5

- User requested a handoff, not more implementation this turn. Resume DL-200 R6
  through the available finishing point. Read this section, the current cut below,
  [master §10.3](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-10.md#103-following-priority--dl-200-r6)
  and the [live TODO](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md).
  Use the adjacent sealed SPEC and IMPLEMENTATION by section. No need to load
  the 11k lines of historical handoffs below. Six partial rows, not full acceptance.
- Live checkout `main` and local `origin/main` both `533717a4` (shared guidance),
  **not** the older `f311615f` cut. Includes signed `c1fd1c0a` (settled Sandbox
  setters before private approval, 15 tests) and `66cc627a` (ABI 3 host contract
  checks before spawn, exact offer before publication, 109 tests). No new push
  authorization. No subagents, downstream edits/repins, other worktrees, or UX
  lane access. Exclude `.agents/plans/ux` and `.agents/plans/ux/**` in Git checks.
- **First: finish #186, Phase 4, uncommitted; index empty.** Review and preserve
  `crates/aw-store/src/{observation,principal_groups}.rs`, `src/agent_jobs.rs`,
  `src/agent_jobs/mixed_roots.rs`, `.agents/docs/SDK.md`, and the DL-200 `TODO.md`
  entry “Job read authority”. These six paths are the pending checkpoint.
  This handoff file is a seventh, separate unstaged documentation edit.
  Native status and versioned reads share `agent_or_turn_in`; check caller/origin,
  source disclosure and owner-only Queue visibility. `agent_revision_watch`
  reauthorizes on Store wakes alongside bounded router retirement/transition
  hints. Group edits wake after commit without Agent rev fanout. Keep finite
  settlement, Agent revision, and visible-version waits distinct.
- Resumed gate **`job-3107088-2849` completed**, `/tmp/pi-bg/job-3107088-2849.log`:
  **43 passed, zero failed/ignored** (12 CLI, 7 Jobs, 11 Store, 13 Control),
  strict Clippy, durable CLI (two existing warnings), fmt/diff; final marker
  `DL200_JOB_AUTHORITY_WAKE_EXIT=0`. Use this result, not the interrupted older
  job. No known running Cargo writer. If unchanged and reviewed, sign just the
  six paths, inspect cached stat/check first, `git commit -S --only` then
  `git verify-commit HEAD`. Summarize each coherent checkpoint to the user.
- **Next #185:** one integrated Linux gate on the resulting commit. Follow
  [BUILD-STATUS](BUILD-STATUS.md#validate-the-current-candidate) and the live
  TODO Phase 7 “integrated replay gate”. Set `AW_DOTLINK_STDIO_TEST_BIN` to
  `realpath ../dotlink/target/debug/dotlink`, `AW_NODE`, `AW_BASH`, `AW_GIT` to
  absolute installed tools. `cargo test --workspace --locked --offline --no-fail-fast`;
  serialize Cargo through rustdoc. Run long checks with async notifications, not
  blocking attach. Inspect raw failures, counts and ignored tests, not just exit.
  Reuse applicable evidence. The previous 3,220 passes at `8b09472e` are historical.
- Continue available scope in the live plan, not the paused wider harness. A
  possible follow-up is user security-epoch wakes in `identity_continuity.rs`
  and `oidc_login.rs` (investigated only; no edits or qualification). Do not
  infer approval for schema changes, Project retirement issuance, finite wait
  changes, production containment, or Nix hash overrides. No push without fresh
  approval for the exact set.

## Current cut — 14 December 2026

- [Workspace](../plans/workspace-views/TODO.md): 235/240 original entries.
  Stale/expiry, local handoff and distinct-member View withdrawal qualified
  within the recorded limits. External custody, platforms and UX remain open.
- [DL-200 R6](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md)
  is active. Use its current scope and verification, not the historical
  Phase-0 or Workspace next-step text. [SDK migration](SDK.md#migrating-older-model-tools)
  covers retired installers and lost-ACK recovery. The wider harness stays paused.
- Native `jobs_send` now takes ordinary Agent text or Process-root stdin/EOF,
  not a mode. Only Send uses `aw-jobs-v2` (interface 2). A positive read
  offset is normal; verify continuity and explicit ACK credit. Native
  finite Get still waits for settlement, not revision changes.
- [ABI 3 Rust hosts](SDK.md#bind-abi-3-tools-agent-gates-and-views-from-a-rust-host)
  can bind pinned members. A scoped [authored Read](SDK.md#lend-one-journaled-native-read-to-an-action)
  is not generic Tool execution. [Stop](SDK.md#request-one-host-approved-process-stop)
  requests one running Process root, not launch or exit. Keep original
  dispatch deadlines, Handler attachment fences and explicit supervision.
- Reconnect with the original IDs. [Sandbox source changes](CLI.md#change-a-managed-git-source)
  use one ID namespace: never reuse an attach, replace or remove ID for
  another change. [Git capture](CLI.md#capture-a-git-checkpoint)
  replays the literal selector, but offline recovery needs the original
  canonical Agent. Bound taskless Agent creation now retains publication
  through activation failure; older calls without recorded IDs cannot be inferred.
- Linux at `8b09472e`: 3,220 workspace tests passed, 20 ignored.
  Separately, all 17 selected opt-in tests passed.
  See the [product gate](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md)
  for separate opt-ins and package prerequisites. Native Nix stopped
  before AW on a bootstrap archive hash mismatch; portable is unverified.
- Next decisions: finite wait semantics, durable Agent State migration and
  Project checkpoint-retirement issuance. Keep unproven containment and
  source/provider authority closed. No production grant, new schema,
  dotlink repin or release follows from these local checkpoints.

## Earlier owner priority — 10 December 2026

The owner changed the continuation order after the parity review. This
instruction supersedes the older daily-coding next-checkpoint text below;
do not continue required-question recovery until the core priorities are
addressed.

1. **Shared Toolset builder** — scoped implementation/verification closeout
   complete after reconciling the two historical entries and running current
   AW/shared and pinned dotlink tests. [Owning checklist](../plans/ai-native-toolset-builder-2026-11-15/TODO.md#scoped-implementation-closeout--2026-12-10).
2. **Shared runtime convergence** — scoped shared/Linux closeout complete,
   including the actual trusted-selector stock dotlink Bubblewrap smoke.
   Native Windows/macOS explicitly deferred by owner; generic Sandbox/config-v13
   stays frozen. All 128 nondeferred entries checked; seven deferred entries
   remain unchecked. [Owning checklist](../plans/017-shared-runtime-convergence-2026-11-18/TODO.md#scoped-sharedlinux-closeout--2026-12-10).
3. **Workspace views** — protected reads, immediate rematch, resident denial
   and exact persisted grant management qualified. Direct revoke during
   exclusive target maintenance denies original live requester; fresh
   explicit device proof creates new grant/target. Shipping Chrome
   selection, retained pins, stale reply, replacement/revocation and
   original Session/draft/selection/live PTY custody now pass; see
   [§15](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#15-shipping-renderer-target-selection--2026-12-10).
   [§16 native Files](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#16-native-remote-files-selection--2026-12-10)
   passes actual native selection and original Local File/Session/
   draft/caret/live PTY across target revocation.
   [§17 native Git/immutable Review](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#17-native-remote-git-and-immutable-review--2026-12-10)
   passes Changes/Worktrees/Branches, pinned exact Review, read-only
   refusals and scoped revocation without disturbing Local custody.
   [§18 protected Agent/member reader](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#18-protected-remote-agentmember-reader--2026-12-10)
   passes real HTTP Agent-only committed history after writer handoff
   and exact grant revocation, plus Store member ACL withdrawal.
   [§19 native/browser Agent documents](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#19-nativebrowser-pinned-remote-agent-documents--2026-12-10)
   passes exact read-only pinning, source replacement, revoked read
   and Local composer/caret/PTY custody in both real clients.
   Offline/stale/expiry and remaining PTY/partition gates follow. Preserve exact source
   authority and reserved UX ownership.
   [Owning checklist](../plans/workspace-views/TODO.md).
4. **DL-200 R6** — finish selected source/Sandbox/Vault custody, Job traversal
   and disclosure, remaining registries/dynamic Process and proven
   compatibility retirement. Reuse live harness implementations; do not
   duplicate runtime or extension owners. [Owning checklist](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md).
5. **Remaining live programmable harness** — return to unanswered required
   question recovery, Codex/Pi and HP-6–9 as applicable after the higher
   priorities. Work already implemented is retained; overlapping DL-200
   prerequisites may be advanced in their original owners.

L5 is still the only source-authoring connector, on existing main.
Do not alter the root coordinator queue or the reserved UX subtree.
Do not commit/push without explicit authorization. The detailed 10 December
handoff and copy-ready prompt have been refreshed to match this priority;
the earlier recovery design remains preserved as paused work.


**Current cut: 10 December 2026.** Start at [the comprehensive takeover](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-10.md) and [complete history, original design catalog and open-work index](AW-HISTORY-THROUGH-2026-12-10.md). [Copy-ready next-agent prompt](AW-LIVE-HARNESS-NEXT-AGENT-2026-12-10.md).

**Verified published baseline:** `47f2c24b5dbf484d6715f78578a0baaf87542f2d` (or legitimate descendant). Five signed commits verified and live upstream independently confirmed again during this handoff. Source checkpoints `9e1c85e`, `9f51752`, `56db9cf`, `5627f2a`; final published documentation `47f2c24`. Main handoff §§6.9–6.13, §8 and active §10.2.1 are refreshed, with 924-commit ledger and full open-work maps. Current refresh is local documentation only; preserve it and newer work. No new commit/push authorized.

[Next checkpoint — Workspace views](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-10.md#102-next-implementation--workspace-views): offline/stale/expiry presentation (active master §10.2.1), then remaining partition/PTY gates after actual native/browser Files/Git/Agent custody. [Executed exact grant lifecycle](../plans/workspace-views/REMOTE-DEVICE-TRUST.md#14-exact-persisted-grant-management--2026-12-10) passes real owner list/show/revoke, live requester denial across immediate target restart and fresh explicit issuance. No concurrent target Store admin. [Paused coding checkpoint](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-10.md#104-paused-coding-checkpoint--durable-unanswered-required-question). The approved DL-200 State migration is v78; no migration is authorized for the paused work.

Read AGENTS.md and the plan conventions first. L5 only for authoring; existing main; reserved .agents/plans/ux/ stays opaque including staging. The remaining material below is retained historical context, not the current starting instruction.

## Earlier pointer — 9 December 2026

Read the [9 December handoff](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-09.md) and its [history and complete commit index](../archive/2026-q4/notes/AW-HISTORY-THROUGH-2026-12-09.md). The stock Linux foreground CLI checkpoint is signed `75e8f17`. Its parent `313bb44` is the verified published checkpoint. The implementation and handoff are retained on L5’s local `main` by request. The [starting prompt](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-09.md#starting-prompt) includes the repository, verification command and first work item.

The [parity tables](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-09.md#codex-and-pi-product-status) distinguish runnable local workflows from milestone, interoperability and release gates. The [next checkpoint](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-09.md#next-checkpoint) is isolated descendant cancellation and inspection of the original Job after loss of its owner during execution. Both fresh-CLI recovery of a settled SQLite Turn and foreground execution without persistent state passed on unprivileged Linux.

## Earlier pointer and December 8–9 progress

Start with the [8 December comprehensive handoff](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-08.md) and its [copy-ready starting prompt](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-08.md#starting-prompt). Signed `b1cf29a` lets an application select an owner-granted external MCP tool for one private child. A sibling on the same revision keeps its own grants. Signed `1ba0464` completes the handoff's proposed two-child consumer on a running Linux owner. The [current consumer guide](../../examples/sdk-client/README.md#recover-a-handoff-between-two-children) covers reopening the parent Session between child submissions and explicitly running an accepted follow-up by its original send key. The coordinator now saves the reviewer’s binding and Agent revision before sending and compares the settled Turn’s admission with that decision. The [sibling workflow](../../examples/sdk-client/README.md#recover-siblings-sharing-a-tool-root) saves the first child’s answer as a new child’s initial task and recovers that pending Input by its creation key after shutdown.

The [Codex-style daily coding delivery plan](../plans/live-programmable-harness-2026-11-28/CODEX_PARITY.md) is the current product priority. The [latest L5 checkpoint](../plans/live-programmable-harness-2026-11-28/CODEX_PARITY.md#l5-implementation-checkpoint) covers ambiguous browser submissions, same-Turn steering, a separate queued follow-up on the eligible private Linux owner, and the stock memory-only ordered media workflow across compatible API adapters and strict final answers on Responses. The [queue check](../../examples/sdk-client/test_web_followup.py) observed a distinct second Turn after every client had disconnected. Its `--restart` run stopped a real Process, reopened the original Session, inspected effects and explicitly resumed the same queued Input. The [inline question check](../../examples/sdk-client/test_web_question.py) recovered two optional questions while a real Process ran and delivered one answer exactly once to the original Turn. The same check with `--required answer` finished a background Process while the report waited, discarded an earlier proposed write, and wrote the report once using the accepted answer. Skip, Stop and expiry each left both proposed files absent. Cold inspection recovered each outcome. The [side question workflow](../../examples/sdk-client/test_web_side.py) recovered an answer during a foreground Process using the earlier conversation and active prompt. The main Turn then completed while a second side request was outstanding. SQLite recorded the side attempts separately. The [native write approval workflow](../../examples/sdk-client/test_web_approval.py) reviewed and approved a hash-matched repair, passed the same previously failing test and opened the unstaged Git Review. The browser card compares the proposed replacement with original text when the paired Files view can read it. Declining a revert preserved the repair. An independent editor then changed the file. Approving a stale conditional write preserved that editor’s bytes, and a second client reopened the original Git Review by ID. A restarted owner recovered all three approval decisions without another model request. The Linux launcher's [repository check](../../crates/aw-process/tests/sandbox_repository.rs) passed as UID 1000 in an L5 KVM guest, including the read-only source, writable build directory, private-file and loopback checks. An [ordinary Rust Agent](../../crates/aw-tools-adapter/tests/sandbox_bash.rs) then ran direct Bash and a Graph Bash node under the same profile and produced `42`. The full Linux one-shot CLI now selects this profile explicitly. Its [stock workflow](../../examples/sdk-client/test_sandbox_bash.py) recovered the settled Turn and original Bash result through fresh SQLite readers and also ran in memory-only mode. Next, qualify isolated descendant cancellation and original Job recovery after an owner loss during execution. Profile selection for the long-running and paired browser owners also remains open. Cross-process resumption of an unanswered required question remains open. Direct prompt continuation across a pre-dispatch owner loss still needs durable payload custody. The [private browser media workflow](../../examples/sdk-client/test_web_attachments.py) now submits, recovers and downloads ordered original attachments through a lost response and owner restart. The [structured-answer check](../../examples/sdk-client/test_web_structured.py) carries the screenshot and caller-selected schema through a real file read. The browser and attached Rust client recover both a validated result and a schema failure with the original usage after owner restart. Live visual understanding still needs a qualified vision model. Isolated execution, IDE and hosted workflows precede the Pi extension SDK.

The [roadmap and Codex / Pi comparison](AW-ROADMAP-AND-CODEX-PI-PARITY-2026-12-08.md) records the current L5 checkout, scoped milestones, local browser and child-recovery checks, and the remaining product and release gates.

The [commit ledger](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-08.md#complete-commit-ledger) covers all 886 reachable commits through that implementation. The [historical reading map](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-08.md#original-design-and-implementation-history), [143 original plan records](../archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-03.md#appendix-b-all-143-retained-original-plan-records) and [open work by owner](AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-12-08.md#remaining-work-and-acceptance) give the supporting decisions, specs, qualification and outstanding gates. Entries below are dated checkpoints.

## Shared Control — 2026-12-03

V1 exact-Turn parity (`6fc77fa`) passed in the existing `host_control` integration. MCP
cancelled the running Turn; attached Rust recovered the original receipt after
close. All three surfaces read the journaled cancellation, independent of
provider uncertainty. MCP also returns the full structured answer when escaped
text fits its result budget; JSON escaping is not block metadata. The protocol
and server share the exact compact JSON byte counter in `aw-tools`.
A journal-only reload cannot claim queued input intended for an installed native
harness. The Store checks the binding before opening the payload; the prepared
receiver can still claim the same input. V2 and HP-1–3 remain open.

## Retained Job pages — 2026-12-03

Finite native and model-facing reads now share the legacy Job tool’s page semantics
in `aw-tools`: return the complete page when it fits, otherwise report the raw
continuation and credit only the represented bytes. No change to retention or
ACK authority. See the [live TODO](../plans/live-programmable-harness-2026-11-28/TODO.md#shared-retained-job-page-rendering)
for the regression and results. The native history consumer now uses
`JobsHistoryRead` and `JobsGet` through the same scoped Read port. Agent-root
history backs up by whole records to fit its cursor; exact Turns never return a
cursor they cannot resume. The latest result is read directly from the authorized
Turn and rejects history cursors. Wire Agent/Turn reads reject byte offsets and
Base64 rather than silently returning history text. Finite stream reads are unchanged.
Only `^` queries the parent relation. History paging skips borrowed rows and encodes
only page candidates; the original Store still verifies committed provenance.
SQLite, JSONL and portable readers now borrow the core restore validator rather than
building a disposable conversation. Agent load moves its validated history.
Paged history collects provenance in the same SQLite snapshot rather than walking
every verified node twice. Latest results still use the plain view; neither is
an indexed history seek. The 48-character history cursor authenticates the row
index against the ref, filter and current disclosure without carrying those fields.

## Auxiliary Prompt admission and cancellation — 2026-12-03

Signed on L5/main: `9742228` exposes the SQLite-confirmed side/title kind only to
the selected Prompt; `01e19d9` carries the captured Agent owner's cancellation
into that original auxiliary attempt. Before intent there is no attempt; after
intent the journal settles, retaining reported usage without publishing cancelled
text. Neither change grants Tool access. Core auxiliary (7), real SQLite
auxiliary/reopen (1) and strict core Clippy passed. No push or deployment.

Ordered delivery now checks original authority at each interested Prompt/Step.
The SQLite host revoked Session access in its After callback: the selected Hook
did not see paid text; usage still settled. Core all-features lib (147 passed/1
ignored), auxiliary (7), SQLite (1), normal-stack CLI Jobs (15), strict core
Clippy, full CLI check and all-features host test build passed.

Caller cancellation inside a synchronous Hook reproduced on `e66de07`.
The same pinned caller/owner signal and absolute timer now guard each delivery,
provider dispatch and final output release. Begin/finish remain non-cancellable.
Core auxiliary 7, SQLite native/reopen 1, CLI policy 4 and Jobs 15 passed;
strict core Clippy and full CLI check passed.

Signed `65680d5` closes the synchronous caller race. The CLI now uses
`Agent::run_auxiliary` for `/btw` and `/title-generate`: fixed Prompt preparation
and original execution share one deadline and interrupt. Fixed callbacks still
receive no admitted purpose or Tool port. Core auxiliary 8, SQLite native/reopen
1 and CLI policy 4 passed; core lib 147 passed/1 ignored, strict core Clippy,
full CLI check and all-features host test build passed.

Signed combined path: `a5fc7ca`. Child decisions now honor both invocation and
owner cancellation. A cancelled guardian leaves its original claim without paid
intent or Tool dispatch. All 17 CLI binary `subagents::tests::` passed with
pinned Bash and Git, including the participant-funded successor.

The old child queued a plain Input. Parent Submit and the stored payer could
not authorize the child. The self-pay path below keeps that refusal for hosts
without a standing rule.

## Participant child prerequisites

`cc229e3`: the durable owner can drive an accepted participant Input with a stop
token, not a provider override. An already-stopped driver leaves the receipt
Accepted; the next live drive uses the admitted payer once. Actor-owner suite: 49 passed.
The child budget journal now holds the original SQLite handle directly, uses
its Session ID for accounting and forwards the caller's identity and segment.
Before the fix its context check passed without an admitted segment; now it
refuses (`c2a2103`). Assistant/Tool journal writes now move the original entry
without a wrapper future or payload clone. Stable-child, whole-graph and
recursive-budget tests and the all-features CLI check passed.

Design decision: [per-fork funding](../plans/live-programmable-harness-2026-11-28/DESIGN.md#96-who-pays-for-a-fork)
supports participant pays, sponsor pays or participant choice. Permission to
spend is distinct from permission to pass sponsorship on. A standing owner rule
can cover matching children; it must authorize the actual child before dispatch.
The opt-in transient path now supports same-Domain self-pay. The Store grants
only View + Submit on the exact child at start. Its owner-bound Agent has no
default payer. Each new attempt requires the original child Input, a current
access generation and the matching model ordinal. The delegation root counts
attempts, not currency. For a proposed peer fork, `aw_store::sponsored_fork`
checks the source export and destination acceptance against one exact offer.
`Offer::prepare_input` binds it to the resolved peer child's first participant
Input, using the destination writer and existing Submit/disclosure checks. The
owner can inspect or reject this Prepared proposal. An explicitly configured
native `BudgetIssuer` enables acceptance/claim and reserves once per original
model attempt before provider dispatch. Separate settlement reads the durable
receipt even after revocation. Unknown outcomes remain held. AW ships no
monetary backend or default CLI sponsor. A native host can authorize one
terminal B → C hop: both original A → B grants must permit re-delegation,
B and C must lease the narrowed route, and A's issuer must validate and
reserve against the separate grant and original balance. No C → D right.

## Routing classifier — original disclosure and settlement

On `a5fc7ca`, the second classifier Step saw evidence after immediate caller
cancellation; the actual SQLite R2 Hook also ran after the host revoked source
access. Routing now shares the static provider-delivery gate with auxiliary
execution. One pinned caller/owner signal and timer span callbacks, dispatch and
release; original journal begin/finish remain non-cancellable. No new Tool or
receipt. After-reply revocation withheld the candidate but settled usage (7/5).
Cancellation during finish withholds delivery without erasing the selected fact.

Locked/offline: core lib 149 passed / 1 ignored, auxiliary 8, Store routing 10,
CLI lib policy 4 and whole-graph delegate 1; strict core Clippy, all-features CLI
check and scoped format/diff passed. Separate from the unsigned child patch.
Routing checkpoint: `414e127`. A prepared native Tool now checks both original
cancellation sources before validation and immediately before dispatch, borrowing
the sealed arguments. The cancellation regression, whole-graph delegate and four
policy tests passed (`9e32e82`). Empty-slot and disabled-policy passthrough (`41735a3`) also
stop at native entry; active routes retain their own replay checks. The policy
router borrows JSON until a prepared executor must retain it. Scripted Read,
Graph and Bash workflows completed in 2, 2 and 5 provider rounds; no live
performance claim. The router also reuses one canonical request digest across
lookup, fresh admission and remote intent without changing stored fingerprints.
Whole-graph delegate, remote projection, four policy tests and full CLI check passed.
Next: exact participant child Input authority; no implied grant. HP-1–3 and a
matched vLLM endpoint/model remain open.

## Signed authored Read checkpoints — 2026-12-03

The 29-path checkpoint below was authorized for local commit. Display/wire
is signed `59063c4` (13 paths); typed Read siblings, Jobs projection and
real consumers are signed `7f2be5e` (12 paths). Exact source identities,
parents, trees and SSH signatures verified. No push. The following
unstaged-state descriptions are historical; see the live TODO for later work.

## Earlier checkpoint — 2026-12-03, typed authored Read request

On L5/main, HEAD and parent match the signed recovery baseline
(`2075a07` / `42cda6b`); verified against the configured SSH public key.
The requested 17-path snapshot had already advanced to 25 unstaged paths.
All 21 implementation hashes matched Appendix D plus the sibling checkpoint
below before editing. No staged owned paths; no commit, fetch, push or deploy.

- `NativeReadPort::call_typed` accepts a concrete `AuthoredReadRequest` and
  borrows the acknowledged `ToolRecord`. Its static Tool name is a codec
  selector, not proof of a registration or a grant. The port selects and
  captures the live binding before encoding. The original registered Tool
  still validates the bounded arguments. Both call forms share one private
  dispatch, exact grant/Actor rechecks, budgets, child intent and receipt.
  Authored dispatch reuses the validated argument length for byte accounting.
- `aw_tools_adapter::JobsGet` is the shared borrowed status request;
  `finite_job_get::FiniteJobGet` remains available. Omitted tail and explicit
  zero retain different meanings. The opt-in history consumer uses zero;
  no Process payload requested. No change to Jobs history row shape or ACL,
  no new Tool, default grant, provider message, schema or dependency.
- Real root consumer: actual Jobs router/Actor/SQLite, parent-only provider
  result, restored exact child arguments and receipt, redaction, revoked second
  grant. External Store integration: independently authored native request (no
  serde bound) exercises the same port and original SQLite journal. These are
  not the complete public embedded/attached/MCP composition gate.

**Owned scope:** 25 implementation + the same four docs = **29 paths**,
unstaged. Appendix D's 13 hashes and the previous table's journal.rs,
agent_jobs.rs, kernel turn.rs and JSONL lib.rs are unchanged. The other eight:

| Path | SHA-256 |
|---|---|
| `crates/aw-agent-core/src/tool.rs` | `b41108883d7a360d67765a736803ce3dba328aa2da16f430402b4cea1a00893a` |
| `crates/aw-agent-core/src/lib.rs` | `cdf2a1fd4f036e6096e4a2a8c0c3adb5f78e3c2667a87c7475d8d1591e3f8421` |
| `crates/aw-agent-core/src/agent/authored_read.rs` | `7525cab8b67e3279a21f0109f88fae79ed3309a3248810760e41d0f8ed5d14d6` |
| `crates/aw-tools-adapter/src/finite_job_get.rs` | `a3a61904517794508139cbeefbce4d67f44bf69ff147124717542bb3236eea6d` |
| `crates/aw-tools-adapter/src/jobs_tools.rs` | `d9aeaaf58992be17a3c717231c211002082c27fbad2f3922ea6a648eee031721` |
| `crates/aw-tools-adapter/src/lib.rs` | `4a0fe17a0368de93910ce74f1167e7e33c85593cbadba2264f85a839bb6e37b4` |
| `crates/aw-store/tests/store.rs` | `1be5561d83568f5c729e894954f6361f1e7bca3ddac6d98733de3e0c3f4b69bd` |
| `tests/jobs_list.rs` | `ff5956f0d7c639c240475af735de5334bd4666acf9c89de322c66ce0ac2df713` |

**Verified:** core 181 passed/one ignored; SQLite authored Read (11
scenarios), 15 Jobs integrations, five finite Get regressions, persistent
HTTP, headless and both terminal readers passed. Affected Clippy, minimal
CLI and scoped formatting passed; exact commands and exceptions in the
[live TODO](../plans/live-programmable-harness-2026-11-28/TODO.md#typed-authored-read-request--2026-12-03).

**Next executable boundary:** qualify original causal admission for one
non-Tool role before exposing any effectful port to it. Start at ContextProgram
projection and Prompt preparation in `Agent::prepare_provider_projection`:
on initial admission these precede `begin_with_context_projection`. Identify an already
admitted operation or refuse before effect; a prospective Turn ID or a
synthetic Tool parent is not an admission. Test missing admission and
cancellation against the original owner before extending dispatch. Keep Hooks
at Tool stage, recursion, source/claim routes, broader effects and default
registration out. HP-1–3, coexistence/retirement, typed State and external
gates remain open. Confirm scope before any signed commit; no push.

## Earlier checkpoint — 2026-12-03, bounded native Read siblings

HEAD remains `2075a072539202a043e0a3aec51b8b2a4b66b4e6` on main, parent
`42cda6b90eace23f63f5fc674a9c0c3f79312774`. No new commit, fetch, push or
deployment. Verified prior 16 source hashes and empty owned index.

The original native singleton parent can now call explicitly selected native
Read leaves sequentially, including repeated calls to one leaf.
`authorize_authored_reads(parent, targets, max_calls)` selects 1–32 exact
weak-pinned leaf registrations and a per-callback admitted-child ceiling
1–128, still bounded by the original Turn budget. The singleton constructor
remains ceiling 1. `target()` returns the first selected name, `targets()`
borrows the full selection. No implicit call or grant. Current authority,
one open child, receipt-before-next-child, parent cancellation/deadline,
remaining bytes and reserved provider suffix remain original. An interrupted
child prevents further siblings in the shared journal validator; an admitted
callback failure/drain cannot resume. No new storage format or owner.

**Verified:** kernel 35; core 181 passed/1 ignored; SQLite native fixture
11 scenarios; JSONL normal/recovery/fork with two siblings; CLI Jobs 15
including real jobs_read + jobs_get under the original Actor/Store.
Initial core journal filter selected zero tests; corrected full selected core
suite. Scoped formatting/whitespace passed. Persistent HTTP regression passed. Strict core all-features/all-targets
Clippy passed (initial nonminimal boolean corrected; two prior journal
test clone lints fixed). Focused journal, SQLite and native Jobs consumer
rerun passed on corrected source. CLI lib/jobs_list Clippy passed with
existing large_enum_variant exception; minimal CLI passed with two existing
dead-code warnings. All owned jobs terminal and ACKed.
Rust/Cargo 1.95.0; no pinned 1.98.1, workspace-wide, cross-platform,
performance or release qualification.

**Current continuation source identities** (SHA-256; the 13 recovery
implementation paths in comprehensive Appendix D remain byte-identical):

| Path | SHA-256 |
|---|---|
| crates/aw-agent-core/src/agent/authored_read.rs | 63fe67dd7eebbd56f6b384afd979b3d8d3c205a714cc8c3b84e7e652addb34f2 |
| src/agent_jobs.rs | 87e80fd976de862dd3606af38cfe6ea24bc990948bd99e24b07a210cf1099203 |
| tests/jobs_list.rs | c495c29ef5eb8e5e11790653c69b18631a54113d6b50186a2bcf3689fbf0b52f |
| crates/aw-agent-core/src/tool.rs | beb25e1d3b742eb99389a6babf42ddbe3ffcaa7b53b390a46f3c50aeb9a3a50b |
| crates/aw-agent-core/src/journal.rs | 64b74cfde80c5ff3f5e5d290dad6572963ec059208ece4301d42a0e01bd5f02d |
| crates/aw-agent-kernel/src/turn.rs | 419fa72a0e21b47f94261b47281da9617ab143289729db9213b52b284f92b5df |
| crates/aw-store/tests/store.rs | 5af05f58695a1ef1b2aff7829eeabd02e08d188a68b395ca1b26cc1248468f5c |
| crates/aw-store-jsonl/src/lib.rs | 7adc356d86d75bc4b857abe94f2882d84f434d57fb44c6187cf0122d35a8248a |

Combined exact owned scope: 21 implementation paths (13 recovery + eight
above) and the original four docs. All unstaged, no commit authorization
inferred. Preserve unrelated staging/work and reserved UX. The previous
checkpoint below retains its historical identities and scope.

**Next:** read the comprehensive baseline plus this continuation and
[latest live TODO](../plans/live-programmable-harness-2026-11-28/TODO.md#bounded-native-read-siblings--2026-12-03-continuation).
Revalidate exact 25-path scope; commit only with explicit authorization.
Continue typed native role host-port foundation through a real existing
owner, concrete typed request/result and explicit encoded boundary where
needed. Non-Tool roles need their own exact original causal admission
before effects; no fabricated Tool parent. Keep current native Read-only,
nonrecursive, no active Tool-stage hooks, source/claim routes or default
registration. Broader roles/effects, state, auxiliary selection, coexistence,
retirement, ABI3 and HP-1–3 remain open. Coherent ~30-minute checkpoints,
simple reusable Rust, targeted performance, focused tests.

## Earlier checkpoint — 2026-12-03, authored Read receipt + redacted Jobs

HEAD remains signed `2075a072539202a043e0a3aec51b8b2a4b66b4e6`, parent
`42cda6b90eace23f63f5fc674a9c0c3f79312774`. Main only, no push/fetch/deploy.
Revalidated all 13 recovery source hashes, configured SSH signature and
empty owned index; 71 focused browser/HTTP/headless/terminal tests passed.

The remaining redacted Jobs tool_calls reader and opt-in host boundary
are implemented. Authored rows add only same-Turn `authored_parent_call_id`;
original ACL, provenance, pagination, filters and redaction remain. Core
`NativeReadPort::call_record` borrows the original acknowledged ToolRecord
after release revalidation, avoiding an additional output copy; existing
`call` shares that path. Real public LocalHost composition, original AW
Actor/Service/Router and SQLite qualify an opted-in history-summary parent
with the actual jobs_read leaf, restored child receipt, parent-only provider
dialogue, metadata-only filtered reader and revoked leaf grant refusal.
No production default; constructor selection required by existing host
composition and unused grants revoked before Actor attachment. External
public-crates-only full consumer qualification remains open.

**Final source verification:** 15 Jobs integrations, SQLite native authored
Read (five scenarios), persistent HTTP regression, strict all-features core
library Clippy and scoped formatting/diff checks passed. Broader all-targets
core Clippy blocked by two unchanged journal.rs test warnings at 1168/1173
(`cloned_ref_to_slice_refs`). First fixture hit existing jobs_read-only
configuration refusal; fixed fixture, not the host policy. Rust/Cargo 1.95.0.
Final CLI lib/bin/jobs_list Clippy passed with the existing
large_enum_variant exception; minimal CLI passed with two existing dead-code
warnings. All owned shell jobs terminal and ACKed.

**Additional owned source** (SHA-256, relative to AW):

| Path | SHA-256 |
|---|---|
| crates/aw-agent-core/src/agent/authored_read.rs | 31e40e61babdbde9a9a4548c8c3a79fa8b38132ade0f82756d559bd4b0d5d6b1 |
| src/agent_jobs.rs | 87e80fd976de862dd3606af38cfe6ea24bc990948bd99e24b07a210cf1099203 |
| tests/jobs_list.rs | 3f374cf95a85b27cd372b47242d9281090d0a4f1331e9cdd84e8bf35840fc817 |

Combined scope: 16 implementation (the 13 exact Appendix D paths plus
these three), four original owned docs (live TODO, CURRENT_HANDOFF, Dec 3
comprehensive and next-agent prompt). Docs updated in place. No commit
authorization inferred; all owned paths unstaged. Preserve unrelated
index/work; never inspect the reserved UX subtree or its staged entries.

**Next:** read the comprehensive recovery baseline and latest live TODO
[continuation](../plans/live-programmable-harness-2026-11-28/TODO.md#native-authored-receipt-and-redacted-jobs-history--2026-12-03-continuation).
Revalidate combined scope; commit only with explicit authorization.
Generalize exact native Read scope to bounded selected leaves and
sequential siblings with one open intent and shared causal budgets through
the original TurnMachine and SQLite/JSONL journal. Preserve default
single-call limits; no recursion, active Tool-stage hooks, wider effects,
source-bound/claim-gated calls or default consumer registration. Then
continue typed role ports and the original HP-1–3 gates. No broader
workspace, pinned toolchain, cross-platform, performance/release claim.

## Earlier recovery baseline — 2026-12-03

Native singleton authored Read port
signed locally as `2075a072539202a043e0a3aec51b8b2a4b66b4e6` on `42cda6b`.
SSH signature and parent reverified. Main 16 ahead / 0 behind recorded
`origin/main=f9afafd`; no fetch/push. The interrupted display/wire slice was
recovered and the missing inline terminal view completed by shared renderer.
[Live TODO recovery checkpoint](../plans/live-programmable-harness-2026-11-28/TODO.md#authored-tool-observation-and-display--2026-12-03-recovery-checkpoint):
13 implementation + 4 docs, verified and unstaged. Browser label and embedded
bundle, real persistent HTTP live/settled child origin and original Store
receipt, headless event v1 origin, full/inline terminal and workspace activity.
40 browser model, 26 terminal, 4 headless, 102 web passed/1 ignored with one
unrelated baseline sidebar assertion excluded (286px vs actual committed
292px). Initial missing AW_GIT fixture failures resolved; initial wrong
binary filter ran zero tests then actual library HTTP test passed. Minimal
CLI passed with two existing warnings; default CLI lib/bin Clippy passed
with existing large_enum_variant exception. Rust/Cargo 1.95.0; no pinned
1.98.1, full workspace, cross-platform, performance or release qualification.
No default authored consumer, second commit or push.

**Prior resume boundary (superseded by the current checkpoint above):** read the full December 3 handoff §§0–14 + Appendices A–E, then
the live plan/specification and actual scoped source. Revalidate and commit
the exact owned recovery slice only when authorized. Finish the remaining
authorized reader/opt-in host boundary (the separate redacted Jobs tool_calls
history view still flattens origin), then general typed scoped invocation
through original TurnMachine/TurnJournal and current authority. Current
native port remains one explicit Read leaf under a singleton parent,
original journal, no active Tool-stage hooks, recursion or source-bound/
claim-gated routes. Wider effects/roles, complete causal budgets, State,
independent auxiliary selection, revision coexistence/retirement, ABI 3 and
HP-1–3 remain open. Preserve earlier complete design/history volumes; their
active status is dated. ~30-minute coherent checkpoints, simple reusable Rust,
focused validation, targeted hot-path optimization.

## Prior signed Send and typed List checkpoint — 2026-11-30

The user-authorized seventeen-path Send checkpoint is signed as
`05ac5f3ef4749d6ac5bd21e5bc79b1110077b92b`
(`feat(jobs): expose typed finite input through the original owner`), exact parent
`5abaf42f23ee8ff9c350fef80c6bfd7555e3e94f`. Configured signing, exact paths and
unrelated staging were preserved; signature/tree/parent were verified.

**Typed unified Jobs List is qualified and uncommitted.** The borrowed public
request shares original finite/Agent exposure owners with jobs_list. Exact
independent jobs_list Read, original namespace/owner and both cancellation sources
survive router waits. Whole-budget pagination advances only past consumed roots,
handles retired output and preserves earlier rows before an oversized later row.
It grants no payload, delivery credit, ACK or release and adds no index/ledger.

**17 focused tests passed (eight new)**, including an actual admitted native
jobs_list-only 512-byte consumer and a real SessionStore/AW Router mixed consumer.
Strict adapter Clippy and default/minimal CLI passed. The initial Read-denial
fixture was corrected to original Interrupted/no-output semantics. Minimal retains
two existing warnings. Prior unchanged aw-tools/kernel/dependency and Send-specific
checks remain retained evidence. Rust/Cargo 1.95.0; pinned 1.98.1 remains unqualified.

Main is **28 ahead / 0 behind** recorded origin/main f33c8c2. Current scope is
**16 paths: nine Rust + seven docs; fourteen tracked modifications, two new files,
empty owned index**. All five owned jobs are terminal, consumed and ACKed.
No fetch/push or second commit; unrelated/UX staging and physical Sandbox remain
untouched. Signed finite operations and original reconciliation remain intact.

Use [comprehensive §19](../archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md#19-signed-send-and-typed-list-continuation)
and the latest [live-plan TODO](../plans/live-programmable-harness-2026-11-28/TODO.md)
for exact hashes, commands, scope and next boundary. Revalidate List, then qualify
typed finite Subscribe through the existing source-wake/replay owner. Broader
List ref/scope/tree/high-water/restore contracts and full HP-1–3/V1–V7 remain open.

## Prior signed Cancel and typed Send checkpoint — 2026-11-30

The user-authorized fifteen-path Cancel checkpoint is signed as
`5abaf42f23ee8ff9c350fef80c6bfd7555e3e94f`
(`feat(jobs): expose typed finite cancellation through the original owner`),
exact parent `60a28403b798a2e40e42decefbbf1098bb649b8a`.
Signature/tree/parent/exact paths were verified before main publication; configured
signing and unrelated staging were preserved.

**Typed finite Send is now qualified and uncommitted.** Borrowed Text/EOF shares
the original Job replay and Process input owners. Exact jobs_send/process.input
and original namespace/owner/cancellation survive routing and queue waits through
synchronous original-queue handoff. OS writes remain asynchronous and may partially
complete; post-handoff failures remain Unknown. Factual Process replies and later
projection failures preserve committed results without repeating input.

**25 distinct focused tests passed (12 new)**, plus strict core/Process/adapter
Clippy and default/minimal CLI. The initial receiver-loss hang was fixed using the
original queue closure signal; factual reply precedence, Actor-gate failures and
wire Graph/mode validation order are covered. Minimal keeps its two prior warnings.
Earlier aw-tools/kernel/dependency checks remain retained evidence. Rust/Cargo
1.95.0; pinned 1.98.1 and broader foundation gates remain unqualified.

Main is **27 ahead / 0 behind** recorded origin/main f33c8c2. Owned uncommitted
scope is **17 paths: ten Rust + seven docs; sixteen tracked modifications, one new
file, empty owned index**. All six owned jobs are terminal, consumed and ACKed.
No fetch/push or second commit; unrelated/UX staging and physical Sandbox remain
untouched. Signed Read/ACK/Finish/Get/Cancel and original reconciliation remain.

Use [comprehensive §18](../archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md#18-signed-cancel-and-typed-send-continuation)
and the latest [live-plan TODO](../plans/live-programmable-harness-2026-11-28/TODO.md)
for source hashes, commands, exact scope and next boundary. Revalidate Send before
continuing to the next original-owner operation/native consumer. Generic invocation,
Hook/Context ports, callback expiry, causal limits, broader selection/State/retirement
and full HP-1–3/V1–V7 remain open.

## Prior signed Get and typed Cancel checkpoint — 2026-11-30

The user-authorized typed Get checkpoint is signed as
`60a28403b798a2e40e42decefbbf1098bb649b8a`
(`feat(jobs): expose typed finite status through the original owner`),
exact parent `e434b0fc76889a5681f6aa24311e670e3e1f5d79`.
The exact thirteen-path tree and signature were verified before main publication;
configured SSH signing and unrelated staging were preserved.

**Typed finite Cancel is now qualified and uncommitted.** The public borrowed
operation shares original revision-checked cancellation and existing
Pending/Ready/Unknown replay with the wire edge. Exact jobs_cancel/namespace/
owner/cancellation survive router callbacks and async original control preparation.
Nonblocking original state/transition guards fence intent and original runner
selection. Known post-intent snapshot/projection failures retain factual replay,
including after row expiry; uncertain transitions remain Unknown. No payload grant,
delivery credit, output ACK or second ledger is introduced.

**26 focused tests**, strict adapter Clippy and default/minimal CLI passed.
A native fixture was corrected to close stdout and flush its short retained tail
before cancelling the still-running Process; production buffering/deadline were
unchanged. Router regrant and expired factual replay review findings were closed.
Original reconciliation and signed ACK/Finish/Get/Read remain. Older aw-tools/
kernel/dependency cuts are retained evidence; pinned 1.98.1 remains unqualified.

Main is **26 ahead / 0 behind** recorded origin/main f33c8c2. Current scope is
**15 paths: eight Rust + seven docs; thirteen tracked modifications, two new files,
empty owned index**. All six owned jobs are terminal, fully read and ACKed.
No fetch/push or second commit; reserved UX/unrelated staging and physical Sandbox
remain untouched.

Use [comprehensive §17](../archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md#17-signed-get-and-typed-cancel-continuation)
and the latest [live-plan TODO](../plans/live-programmable-harness-2026-11-28/TODO.md)
for exact hashes, commands and scope. Revalidate Cancel before choosing the next
original-owner operation; finite Send needs a separate stdin/replay/outcome audit.
Full HP-1–3/V1–V7 and broader invocation/lifetime/selection/retirement remain open.

## Prior signed ACK/Finish and typed Get checkpoint — 2026-11-30

The user-authorized sixteen-path checkpoint is signed as
`e434b0fc76889a5681f6aa24311e670e3e1f5d79`
(`feat(jobs): expose typed finite output acknowledgment`), exact parent
`9db1145abcce328c48c7ade1f1046509d3d39a13`. Signature verification used the
existing configured key/principal through a temporary allowed-signers file because
the configured verification file was missing; signing/configuration were preserved.

The new **typed finite Get slice is qualified and uncommitted**. Its public borrowed
request shares original finite status/tail projection with the wire adapter,
retaining exact jobs_get authority, namespace/owner and both cancellation sources
across waits. Metadata remains independent of payload authority; optional tails
retain original jobs_read and final combined Actor authority, with no delivery
credit or ACK. Metadata-only custom read gates remain supported. Producer proof
remains preflight. Actual admitted native Finish now composes typed Get.

**20 focused tests**, strict adapter Clippy and default/minimal CLI checks passed.
AW_BASH setup and an invalid below-minimum budget fixture were corrected; a reviewed
cross-callback Actor gap was closed before final qualification. Unchanged aw-tools,
kernel alloc and dependency checks remain retained evidence. Rust/Cargo 1.95.0;
pinned 1.98.1 remains unqualified.

Main is **25 ahead / 0 behind** recorded origin/main f33c8c2. Current scope is
**13 paths: six Rust + seven docs; twelve tracked modifications, one new file,
empty owned index**. All six owned durable jobs are terminal, fully read and ACKed.
No push/fetch or second commit; unrelated/UX work and staging stayed opaque.

Use [comprehensive §16](../archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md#16-signed-ackfinish-and-typed-get-continuation)
and the latest [live-plan TODO](../plans/live-programmable-harness-2026-11-28/TODO.md)
for exact hashes, commands, paths and remaining gates. Revalidate this slice before
selecting another concrete original-owner operation; typed Cancel still needs its
own replay/cancellation/outcome audit. Broader HP-1–3/V1–V7 remain open.

## Prior typed Finish implementation checkpoint — 2026-11-30

Typed Through-ACK and Finish are validated and uncommitted. The current
[comprehensive continuation §15](../archive/2026-q4/notes/AW-LIVE-HARNESS-FULL-COMPREHENSIVE-HANDOFF-2026-11-30.md#15-typed-finish-continuation)
and latest [live-plan TODO](../plans/live-programmable-harness-2026-11-28/TODO.md)
carry exact source hashes, executed commands, corrected fixtures and remaining gates.
The earlier sections below remain historical checkpoint evidence.

- Entry: all seven preserved Rust hashes and the exact sixteen-path scope matched.
- Public FiniteJobFinish/JobRuntime::finish_finite and wire omitted-offset ACK now
  share the original owner. Finish releases unread output without delivery proof.
- Exact independent jobs_ack, original namespace/host/scope/owner, invocation and
  causal cancellation remain fenced through commit. Producer proof stays preflight.
- Original all-target known-terminal/writer/owner checks and stable locking remain.
  An in-flight sibling journal now blocks Finish before any logical ACK.
- Logical completion survives partial physical cleanup and receipt/projection
  failure. Original idempotence, empty-Skip behavior and reconciliation remain.
- **23 distinct tests passed**, including actual native Finish/Through-ACK/read
  consumers. Strict adapter/aw-tools Clippy, minimal aw-tools, default/minimal CLI
  and kernel alloc pass on Rust/Cargo 1.95.0. Minimal CLI retains only its two
  existing warnings; prior dependency counts 94/249/1 are retained evidence.
- Corrected an old direct fixture's Unknown effect and flattened-error expectation;
  it now uses admitted Control and the original Actor-gate denial. The skipped-node
  direct fixture also uses Control. No production authority rule was weakened.
- All three owned jobs are terminal, fully read and ACKed. No remaining owned job.
- HEAD remains `9db1145abcce328c48c7ade1f1046509d3d39a13` on main, **24 ahead /
  0 behind** recorded origin/main `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`.
  Sixteen owned paths, twelve tracked modifications, four new files; owned index
  empty. No commit, fetch, push, new branch or worktree; unrelated/UX work preserved.

Next: select a concrete original-owner operation or actual native host consumer
from the foundation queue. No mandatory next leaf is prescribed after Finish.
Generic invocation/lifetime/causal limits, broader selection/State/retirement and
full HP-1–3/V1–V7 remain open. Pinned 1.98.1 and wider qualification remain open.

## Prior comprehensive documentation checkpoint — 2026-11-30

The new comprehensive handoff consolidates the original AW design and surviving
history, the DL-200 specification chain, all 143 retained archived plan records,
all 50 exact live-harness commits, the current source boundary and every remaining
foundation gate. Its current sections distinguish working native features from
target contracts and historical checkpoints. Appendices preserve the reading map,
archive inventory, exact commit identities and owned-path/hash evidence.
Unavailable standalone early-phase records and pre-rewrite material are explicitly
qualified; the November 29 comprehensive document remains unchanged.

Last verified signed HEAD is
`9db1145abcce328c48c7ade1f1046509d3d39a13`, branch main, **24 ahead / 0 behind**
recorded origin/main `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`.
Typed finite read is signed. The seven Rust files implementing typed finite
Through-ACK remain uncommitted and byte-identical to the preceding qualified
checkpoint. All fourteen entry-file hashes matched before this documentation
update. The prior **13 distinct tests** and strict feature/dependency checks are
retained evidence; runtime tests were not rerun for this documentation-only turn.

This turn adds two documents and updates four existing navigation/checkpoint
documents. Final owned scope is **16 paths: seven Rust files and nine docs**,
with twelve tracked modifications, four new files and an empty owned index.
No source, manifest, lock, schema or ABI change; no commit, fetch, push or new
worktree. Reserved UX/staging, unrelated work and the frozen physical Sandbox
remain untouched.

**Next executable boundary:** qualify and extract typed Finish through the
original Job owner. Finish explicitly releases unread retained output and is
not a loop over Through-ACK. Preserve its all-target owner/known-terminal checks,
original namespace/cancellation/Control commit and factual outcomes after logical
completion when cleanup or projection fails. See the new handoff §10 before
editing. Full HP-1–3/V1–V7 and the independently listed lifetime/selection gates
remain open.

## Prior typed finite Through-ACK implementation checkpoint — 2026-11-30

This prior checkpoint's Through-ACK behavior is preserved by the current Finish
continuation. Its fourteen-path scope predates the two new documents above; use
the current sixteen-path list in the November 30 comprehensive handoff Appendix D
and the latest live-plan TODO source hashes.

Signed entry HEAD: `9db1145abcce328c48c7ade1f1046509d3d39a13`
(`feat(jobs): expose typed finite reads through the original owner`), exact
parent `90c3ff9d23487b6e24e41f96de637799d7bf969b`, author time
**09:56:43 +08:00**. All eleven owned hashes matched the prior sixteen-test
checkpoint. Exact tree, SSH signature and expected-parent publication verified;
unrelated staging stayed opaque. Typed finite read is signed.

The **uncommitted typed Through-ACK slice** exposes FiniteJobAckThrough and
synchronous JobRuntime::ack_finite_through under the original Control ToolContext.
JobsTool delegates its offset-present branch with the original pre-router host.
A Read-effect context refuses; the exact jobs_ack grant remains independent of
jobs_read and the wrapper grant.

The original runtime generation/host and exact peer grant are captured before
Actor/producer callbacks. Original BindingAuthority and Actor commit guard the
operation; a nonblocking runtime state lock checks exact namespace/scope/owner
and invocation/causal cancellation, then stays held through the original manager
mutation. Contention refuses before effect without waiting under authority.
Producer proof remains the existing preflight; no atomic producer-authority
fence is claimed.

JobManager still owns OutputOwner, contiguous delivery proof, monotonic ACK,
idempotent replay and journal/transition fences. A logical ACK followed by
cleanup failure now carries OutputAckCommitted(OutputAck). The adapter reports
committed cleanup or receipt/provenance/budget failure honestly; a faulty Actor
gate after the manager was entered reports uncertainty. No second owner or
replay ledger was introduced. Omitted-offset Finish remains unchanged.

An external public consumer runs through actual Agent::prompt and original
source-bearing ToolStarted acknowledgment. It proves bounded read credit/no
automatic ACK, Read-effect and over-prefix refusal, partial ACK/replay, ACK with
jobs_read revoked, independent jobs_ack refusal and fresh-grant recovery.
Interrupted Control correctly requires original journaled host reconciliation:
the fixture inspects the unchanged watermark, acknowledges that fact through
Agent::acknowledge_reconciliation, then continues. The admission gate is intact.

**13 distinct tests pass:** manager cleanup/proof/journal fences 3; new namespace,
cancellation, exact-regrant and post-ACK outcome regressions 3; original Control
regressions 3; legacy controls 1; unchanged Finish regression 1; external native
ACK/read consumers 2. Strict adapter and aw-tools Clippy, minimal aw-tools,
default/minimal CLI and kernel alloc pass. Dependency counts/exclusions remain
94/249/1. Minimal retains only configured_agent_options/local_provider_account
warnings. Rust/Cargo 1.95.0; pinned 1.98.1 remains unqualified.

Two fixture assumptions were corrected: interrupted Control needs journaled
reconciliation, and a one-byte budget refuses before mutation. The final outcome
test uses a valid 512-byte budget with bounded long original provenance, verifies
the committed watermark, then replays with a sufficient budget. No runtime
limits changed. All owned job stdout/stderr were consumed and ACKed.

**Git checkpoint:** main, **24 ahead / 0 behind** recorded origin/main at
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch/push. Fourteen owned paths:
twelve tracked modifications and two new untracked Rust files; owned index empty.
Rust: aw-tools/src/filesystem/job_manager.rs; adapter src/{finite_job_ack,
job_runtime,job_tools,jobs_tools,lib}.rs; adapter tests/finite_job_ack.rs; seven
existing plan/handoff docs. Seven Rust files are formatted and scoped whitespace
passes. No manifest/lock/dependency, Store/schema, wire or Process ABI change.
Product 0.15.0 and Store71/conditional archive5/replica6/JSONL2/portableAW2 remain.
Historical §12/Appendix A retain exact bytes. No second commit or new worktree;
UX/staging and the frozen physical Sandbox remain untouched.

**Next bounded step:** qualify and extract typed Finish separately through the
original owner. Audit finish_output_for_owner's all-target owner/known-terminal
validation, original namespace/cancellation/Control commit, and post-logical
cleanup/projection outcomes. Reuse the Through-ACK foundation where semantics
match; do not add another ledger or weaken journaled reconciliation. Keep
Through-ACK's validated behavior and original producer-preflight qualification.

Generic ctx.tools.call, Hook/Context invocation ports, callback-completion expiry,
root causal limits and ABI3 remain open. General visibility replacement, wider
roles/Route/Context, pipeline/controller Strategy, State values/CAS/migration,
independent auxiliary selection, admitted old/new overlap, continuation/State
retirement and full HP-1–3/V1–V7 remain open. Broader workspace/platform/performance
qualification is still outstanding.

## Prior typed finite Job read checkpoint — 2026-11-30

This prior pre-commit snapshot is now signed in 9db1145 as recorded above.

Signed entry HEAD: `90c3ff9d23487b6e24e41f96de637799d7bf969b`
(`fix(jobs): retain exact payload read lifetime`), exact parent
`3486a5affa91b9c6a8b657d1aee9619b68c76faf`, author time **08:36:00 +08:00**.
All 10 owned hashes matched the prior 12-test checkpoint; exact tree, SSH signature
and expected-parent publication verified. Unrelated staging stayed opaque.

The **uncommitted typed finite-read operation** exposes FiniteJobRead,
JobReadEncoding and existing OutputPosition/OutputStream through the public
finite_job_read module. JobRuntime::read_finite borrows original ToolContext and
returns existing ToolOutput. Native callers need no JSON request or private imports.
The operation checks bounded references, original configured page/wait limits,
Tail+wait and Graph-root rules, and the original invocation result ceiling.

Original rendering, stream selection and waits moved into one semantic leaf.
JobsTool keeps Agent-history routing and wire parsing, then calls the same
operation with its original pre-router host. Public native calls capture the
original host at their own entry. The existing JobPayloadRead remains across
waits/projection, whole-result validation, final authority check and original
delivery credit. Successful credit describes bytes returned to this native caller;
it does not claim later model delivery. Reading never ACKs. No owner or ledger
was added; the lifetime guard and original Control paths are unchanged.

An external integration test uses public APIs and real Agent::prompt dispatch:
original batch creates a retained result, then an admitted native Tool reads it
only after source-bearing ToolStarted acknowledgment. Its 512-byte registration
ceiling bounds output/credited raw bytes. Four invalid typed bounds refuse without
credit. Revoked jobs_read refuses despite the wrapper's own grant, preserves
original Interrupted/no-output/failed-Turn facts, and a fresh grant permits reading.

**16 distinct tests pass:** original lifetime regressions 3, existing authority/
wait/budget/audience/profile regressions 9, rendering tests 3 and the new public
native consumer 1. Strict adapter Clippy, default/minimal CLI and kernel alloc pass;
dependency counts/exclusions remain 94/249/1. Minimal retains only
configured_agent_options/local_provider_account warnings. Rust/Cargo 1.95.0.
The native fixture corrected two assumptions: original execution failure has no
ToolOutput, and AW profiles can only narrow the built-in wait ceiling. Its final
2,000 ms profile accepts ready reads and rejects 2,001 ms; no runtime limit changed.
All owned job stdout/stderr were consumed/ACKed; source review passed.

**Git checkpoint:** main, **23 ahead / 0 behind** recorded origin/main at
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch/push. Eleven owned paths:
nine tracked modifications and two new untracked Rust files; owned index empty.
Rust: adapter src/{finite_job_read,jobs_tools,lib}.rs and tests/finite_job_read.rs;
seven existing plan/handoff docs. No manifest/lock/dependency, Store/schema, wire
or Process ABI change. Product 0.15.0 and Store71/conditional archive5/replica6/
JSONL2/portableAW2 remain. Historical §12/Appendix A retain their exact bytes.
No second commit, new worktree, UX/staging or frozen physical Sandbox change.

**Next bounded step:** qualify and extract typed Through-ACK through the original
Job owner, then handle Finish separately. Start with JobsKind::Ack,
JobRuntime::with_control_commit and JobManager::acknowledge_delivered_output.
Keep exact OutputOwner, contiguous delivered-prefix proof, monotonic ACK and
journal/transition fences. Require the original jobs_ack Control grant and
appropriate outer Tool effect admission; a Read wrapper must not describe this
mutation.

Before exposing it, bind the existing runtime host/generation and cancellation
through the original commit boundary. Preserve factual outcomes if physical
cleanup or receipt/provenance rendering fails after logical ACK: the current
manager can commit acknowledgment before cleanup returns an error, and the
adapter's broad Denied mapping must not imply proven no effect. Reuse existing
with_revalidated_binding/with_peer_tool_commit and post-entry uncertainty handling.

ACK does not use the Send/Cancel/Subscribe replay ledger. Reuse its original
idempotent manager receipt; do not add a second ledger for extraction. Finish's
all-target/known-terminal validation and physical cleanup need separate coverage.
Select existing Control revocation, post-effect gate, delivered-prefix and
journal-unknown tests only when implementing that mutation boundary.

Generic ctx.tools.call, Hook/Context invocation ports, callback-completion expiry,
complete root causal limits and Process ABI3 remain open. The typed read method
does not supply missing nested Tool admission to Prompt/ToolCall/ToolResult.

General visibility replacement, broader roles/Route/Context, pipeline/controller
Strategy, State values/CAS/migration, independent auxiliary selection, admitted
old/new overlap, continuation/State retirement and full HP-1–3/V1–V7 remain open.
Pinned Rust 1.98.1 and broader workspace/platform/performance checks are unqualified.

## Prior finite Job payload-read lifetime checkpoint — 2026-11-30

This prior pre-commit snapshot is now signed in 90c3ff9 as recorded above.

Signed entry HEAD: `3486a5affa91b9c6a8b657d1aee9619b68c76faf`
(`feat(harness): expose scoped tools to context programs`), exact parent
`9477781d702d843212f96758ccfbcc6ca8508109`, author time **04:42:29 +08:00**.
All 12 owned hashes matched the prior 12-test checkpoint; exact tree, SSH
signature and expected-parent publication verified. Unrelated staging stayed
opaque. ContextProgram qualification is signed, not recounted below.

The **uncommitted internal finite-read slice** adds JobPayloadRead borrowed from
the original JobRuntime and ToolContext. It retains existing generation/JobHost,
Job ID and exact jobs_read binding. Checks conjoin original scope/owner and
invocation/causal cancellation, exact peer grant, live Actor and original producer
proof, then repeat peer and scope/cancellation checks. The capability retains no
runtime/authority guard between Actor and producer checks; original owner locking
remains. The last peer check follows producer availability callbacks.

Canonical finite jobs_read keeps that capture across waits and projection,
validates the whole serialized result, then checks before original delivery credit.
Process status tails use the same fence; default denied tails keep their marker,
explicit denied tails refuse and cancellation/protocol errors propagate.
Tails never earn ACK credit. Original budgets, JobManager, retained producer
plans, ACK/Finish/replay and close admission remain owners. Closing still permits
retained-result inspection. Final checks and delivery credit remain separate;
this does not claim atomic disclosure or generic callback-completion expiry.

Three deterministic regressions failed on old source: scope A→B→A and jobs_read
revoke/regrant exposed retained bytes; an already-cancelled observer also read.
All now refuse without delivered-prefix/ACK proof. The same cancellation test
covers cancellation at the live gate and causal-scope cancellation while the
parent stays live; fresh read/new grant and post-close inspection still work.

**12 distinct focused tests pass:** new lifetime regressions 3, existing peer/
wait/budget/audience regressions 6 and existing rendering tests 3. Strict adapter
Clippy, default/minimal CLI and kernel alloc pass; normal dependency counts and
exclusions remain 94/249/1. Minimal retains only configured_agent_options and
local_provider_account warnings. Rust/Cargo 1.95.0. The initial shell regression
could not locate Bash; its existing AW_BASH input was set to the installed Nix
executable. No fixture or production workaround was added. Final source explicitly
recompiled; all owned stdout/stderr were consumed/ACKed. Source review passed.

**Git checkpoint:** main, **22 ahead / 0 behind** recorded origin/main at
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch/push. Ten tracked owned
paths remain unstaged: adapter src/{job_runtime,jobs_tools,job_tools}.rs and these
seven existing docs; owned index empty. No new files, dependencies, manifest/lock,
Store schema, wire or Process ABI change. Product 0.15.0 and Store71/conditional
archive5/replica6/JSONL2/portableAW2 remain. Full handoff §12 and Appendix A retain
historical bytes. No second commit, new worktree, UX/staging or Sandbox change.

**Next bounded step:** extract the existing finite JobsKind::Read operation into
one typed original-owner helper, shared by JobsTool and an actually admitted
native Tool consumer. Start after Agent-history routing and finite-field
validation; retain host.resolve_job_ref, job_profile.resolve_read_page,
ToolContext.extended_result_budget, stream_for/conditional_snapshot/
wait_for_output, graph_result_page/render_output_page, complete output validation
and original record_delivered_output. Reuse OutputPosition, OutputStream,
OutputPage and SerializedResultBytes; retain JobPayloadRead across the operation.

Keep Agent-history routing and transport parsing with their original owners.
No public signature or native callback port is selected yet. Establish the real
admitted ToolContext, lifetime and root resource limits before exposing one.
The internal borrow does not expire every cloned/detached ToolContext on callback
completion. Prompt precedes admission, ToolCall is whole-batch preflight and
ToolResult follows settlement; none supplies a generic nested Tool admission slot.

ACK/Finish remain on original with_control_commit, exact authority/Actor commit,
control replay/fingerprints and factual uncertainty paths. Do not broaden them
while extracting reads. No direct Tool::execute shortcut, duplicate ledger,
Hook Job port or generic ctx.tools.call. Wider role ports, complete invocation
scopes/causal limits and Process ABI3 remain open.

General visibility replacement, broader roles/Route/Context, pipeline/controller
Strategy, State values/CAS/migration, independent auxiliary selection, admitted
old/new overlap, continuation/State retirement and full HP-1–3/V1–V7 remain open.
Pinned Rust 1.98.1 and broader workspace/platform/performance checks are unqualified.

## Prior scoped ContextProgram Tool inspection checkpoint — 2026-11-30

This prior pre-commit snapshot is now signed in 3486a5a as recorded above.

Signed entry HEAD: `9477781d702d843212f96758ccfbcc6ca8508109`
(`feat(harness): inspect tools in native tool callbacks`), exact parent
`cf510a25f01dc11dc2587a932a051582eb5b7e4e`, author time **04:12:27 +08:00**.
All 13 owned hashes matched the prior 19-test checkpoint; exact tree, SSH
signature and expected-parent publication verified. Unrelated staging stayed
opaque. Prior Tool callback qualification is signed, not recounted below.

The **uncommitted ContextProgram consumer** adds default-absent tool_scope and a
read-only tools accessor on existing ContextInput. The original private input
borrows NativeToolInspection; no mutation or invocation capability is supplied.
The original project wrapper clears inspection when no native host is supplied
and uses the same panic-caught getter for preflight and callback entry.

Original builder/fresh execution validates fixed Context; selected
with_context_program now returns Result<Self> before host binding CAS.
Original initial/restoration and activation propagate refusal. Common preparation
also validates the effective current Context before retaining its exact handle.
A getter that changes to an invalid scope therefore refuses replacement too,
until the host restores valid scope. Tests retain exact Arc/custody behavior;
preparation never evaluates project.

Original Context evaluation borrows registry/actor/policy/current gate and the
selected Toolset in Prompt mode without a mask. visible is prospective because
Context precedes Prompt Hooks. Later final declarations/evidence still recompute.
Recipes select/order/prefix only originally captured authorized ContextBlocks;
full-set capture comparison, selected/discarded/prefix evidence and current source
checks remain original. Later segments reuse admitted Context without reevaluation.

The real native consumer uses the same 15-byte policy for both revisions.
R2's probe scope yields compact actual model context and [15] durable prefix
evidence; restored R1's explicit empty scope yields full actual text and NULL
prefix evidence. The registered probe stays ungranted. Restart independently
rejects an old empty Context scope with all other captures fresh. Core recipes
also qualify A/B selection, default absence, foreign/panicking scopes and
availability revocation across an await.

**12 distinct focused tests pass:** Context units 6, native Context/Route staging 2,
original Store capture/disposal 2, native activation/restart 1 and original driver 1.
Both strict core cuts, all three strict host cuts, default/minimal CLI and kernel
alloc pass. Normal dependency counts/exclusions remain 94/249/1. Minimal retains
only configured_agent_options/local_provider_account warnings. Rust/Cargo 1.95.0;
all five Rust files and scoped whitespace pass.

Independent source review found no remaining blocker. The refined host fixture
initially reused a manual-summary request ID across two plans; original ContextFlow
correctly refused it. The helper now derives distinct IDs from existing attachment
requests; no validator changed. Final source explicitly recompiled and passed.
All owned jobs' stdout/stderr were consumed/ACKed; exact commands are in plan TODO.

**Git checkpoint:** main, **21 ahead / 0 behind** recorded origin/main at
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch or push.
Twelve tracked owned paths remain unstaged: five Rust and seven existing docs;
owned index empty. Rust: core src/{agent,context_program,harness}.rs, host
src/service/harnesses.rs and tests/harness_admission.rs. No new files, dependencies,
manifest/lockfile, Store schema, wire or Process ABI change. Product 0.15.0 and
Store71/conditional archive5/replica6/JSONL2/portableAW2 remain. Full handoff §12 and
Appendix A retain their historical bytes.

**Next bounded step:** settle a native Tool operation capability against an
existing owner-backed peer operation before exposing a generic call API.

Start with JobRuntime::payload_read_authorized/live_auxiliary_tool in
crates/aw-tools-adapter/src/job_runtime.rs and ToolContext::authorize_peer_tool
in core tool.rs. These already use the current exact ToolBindingAuthority binding
and live Actor Envelope. Audit the real jobs_get optional-tail/jobs_read consumer
and choose the narrow read capability, if its existing lifetime/authority contract
can be retained. Then consider ACK/Finish only through existing
with_control_commit, with_revalidated_binding and with_peer_tool_commit, original
control replay/fingerprints and factual uncertainty handling.

Resolve invocation identity, Session/branch and execution-owner binding, scope
generation, cancellation/deadline and causal/resource limits against original
current_host/current_host_for_admission, runner and JobManager custody. Metadata
scope and a peer grant check alone do not authorize an arbitrary Tool execution.
Original source-authority Graph admission provides another existing specialized
pattern; it is not a generic nested-call permit.

No safe generic ctx.tools.call admission seam has been established. Prompt
precedes journal admission/TurnMachine; ToolCall is whole-batch preflight and
ToolResult follows settlement. ToolContext is owned/Clone and retained by existing
Process/Graph work; AuxiliaryExecutor has no original ToolRegistry/ToolPolicy
borrow. Do not copy the borrowed inspection port into either, call Tool::execute
directly, or create a second scope/execution ledger to bridge this gap. Any eventual
call must retain original intent-before-effect, current authority, causal limits,
cancellation and factual settlement. This is an explicit next design gate, not
an implemented invocation capability.

General visibility replacement, wider role ports, complete invocation scopes/
causal budgets and Process ABI3 remain open. ABI2 cannot accept nested ctx calls.
No existing request-cache or mutable Extension State consumer was selected.

Independent auxiliary selection, admitted old/new overlap, continuation/State
retirement, State values/CAS/migration, broader Route/Context, pipeline/controller
Strategy and full HP-1–3/V1–V7 remain open. Pinned Rust 1.98.1 and broader
workspace/platform/performance qualification remain untested.

No second commit/push, new worktree, UX/staging inspection or frozen physical
Sandbox change.

## Prior scoped native Tool callback inspection checkpoint — 2026-11-30

This prior pre-commit snapshot is now signed in 9477781 as recorded above.

Signed entry HEAD: `cf510a25f01dc11dc2587a932a051582eb5b7e4e`
(`feat(harness): restrict native prompt tool visibility`), exact parent
`08970703e95431b8c262431ffa5d11589de02976`, author time **03:39:00 +08:00**.
All 21 owned hashes matched the prior 17-test checkpoint; exact tree, SSH
signature and expected-parent publication verified. Unrelated staging stayed
opaque. Prior native visibility qualification is signed, not recounted below.

The **uncommitted Tool callback inspection slice** extends the existing optional
NativeToolInspection to original ToolCall and serial/parallel ToolResult.
A crate-private Copy enum distinguishes prospective Prompt selection/mask from
a borrow of the originating invocation's existing specs vector. No public field,
registry or retained cache is added. Tool visible intersects those actual
declarations, explicit metadata scope and current original allows_bound;
registered/callable retain their independent meanings and explicit empty stays
empty. Original authority-segment reprojection replaces specs before later work.

The dispatcher checks actual event kind before entry. Tool callbacks never probe
the Prompt visibility getter and receive no mutation port. Generic/auxiliary/
Step/observation dispatch remains absent. Exact original scope validation,
callback timeout/panic/cancellation and continuation custody remain unchanged.

ToolCall remains after the whole-batch declaration, authority and argument fences
and before intents/effects. ToolResult remains after factual settlement; parallel
execution persists all wave receipts before its first result callback. Existing
per-call result limits and live authority still gate publication to the model.

A real companion-capability policy qualifies both serial and actual two-read-wave
execution. Hiding the companion during Prompt leaves it callable but undeclared;
the ToolCall policy denies both proposed work Tools before any intent/effect.
Explicit intended-verdict markers prevent a caught panic from masquerading as
that proof. Fresh preparation restores the companion. Result redaction changes
model text while factual receipts stay original. Oversized projection and
revocation across an awaited callback stop before a later model invocation,
preserving completed effects and receipts.

**19 distinct focused tests pass:** core scope/dispatcher 8, instruction units 6,
three core integration scenarios, native activation/restart 1 and original driver 1.
Both strict core cuts and all three strict host cuts pass. Default/minimal CLI,
kernel alloc and dependency exclusions pass; counts remain 94/249/1. Minimal
retains only configured_agent_options/local_provider_account warnings.
Rust/Cargo 1.95.0; six-file formatting and scoped whitespace pass. Independent
review found no production blocker; its denial-proof gap was corrected and the
final exact scenario explicitly recompiled and passed. All owned job output was
consumed/ACKed; exact commands and limits are in the latest plan TODO.

**Git checkpoint:** main, **20 ahead / 0 behind** locally recorded origin/main at
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch or push.
Thirteen tracked owned paths remain unstaged: six Rust and seven docs; owned
index empty. Rust: core src/{agent,extension,hooks,instructions,tool}.rs and
tests/parallel_read_waves.rs. No new files, dependencies, manifest/lockfile,
Store/schema, wire or Process ABI changes. Product 0.15.0 and Store71/conditional
archive5/replica6/JSONL2/portableAW2 remain. Full handoff §12 and Appendix A retain
their historical bytes.

**Next bounded executable boundary:** scoped read-only Tool inspection for an
existing native ContextProgram, with a capability-aware context recipe as the
real consumer.

ContextInput already borrows the original prompt, identity and authorized
pending ContextBlocks. Add a default-absent ContextProgram::tool_scope and a
read-only tools accessor on that existing input. Reuse original
NativeToolInspectionHost in Prompt mode with the retained Toolset and no mask;
Context evaluation precedes Prompt Hooks, so visible is prospective, never a
claim about final provider declarations. No mutation or invocation port belongs
in this slice.

Validate exact owner/registrations at fixed builder/fresh-execution configuration,
selected FrozenHarnessInstallation::with_context_program preparation before CAS,
retained Context in unchanged replacement, and each callback. Scope-getter panic
handling must be explicit; the existing context_program::project catch protects
authored project construction/polling,
not an earlier getter. Preserve original timeout/cancellation and current
authority checks. Propagate selected preparation failure through original host
initial/restoration and activation paths rather than publishing invalid custody.

Extend an existing native Context scenario: choose/order/prefix already captured
Tool-specific documentation according to current scoped callable/selected Tools.
Assert actual model context and original selected/discarded/prefix evidence;
cover default absence, foreign/stale scope refusal, revocation across await and
fresh original-owner captures after restart. Retain original ContextFlow capture,
admission and source authority; later authority segments reuse admitted Context
without rerunning the recipe. No new source lookup, registry, cache or ledger.

Native Tool invocation remains a separate open gate. Prompt preparation precedes
journal admission and TurnMachine creation; ToolCall is inside original
whole-batch validation, and ToolResult follows factual settlement. Adding a
borrowed field to owned Clone ToolContext would require a separate audit of
detached operation custody. An eventual call consumer must reuse original prepare_tool →
acknowledged ToolStarted → intent_recorded → current authority → start_effect →
factual settlement, with original causal limits, cancellation and execution
ownership. Do not add a direct Tool::execute path or a second ledger.

General visibility replacement, wider role ports, complete invocation scopes/
causal budgets and Process ABI3 remain open. ABI2 cannot accept nested ctx calls.
No existing request-cache or mutable Extension State consumer was found; do not
manufacture one to close those gates.

Independent auxiliary selection, admitted old/new overlap, continuation/State
retirement, State values/CAS/migration, broader Route/Context, pipeline/controller
Strategy and full HP-1–3/V1–V7 remain open. Pinned Rust 1.98.1 and broader
workspace/platform/performance qualification remain untested.

No second commit/push, new worktree, UX/staging inspection or frozen physical
Sandbox change.

## Prior native Prompt Tool visibility checkpoint — 2026-11-30

This prior pre-commit snapshot is now signed in cf510a2 as recorded above.

Signed entry HEAD: `08970703e95431b8c262431ffa5d11589de02976`
(`feat(harness): expose scoped tools to instruction programs`), exact parent
`e5c25ddee14d43f6e86a03859944221e30165495`, author time **03:11:26 +08:00**.
All 10 owned hashes matched the prior nine-test checkpoint; SSH signature and
expected-parent publication verified. Unrelated staging remained opaque.
The typed instruction consumer is signed; its prior qualification is not recounted.

The **uncommitted native visibility slice** adds a distinct host-issued
ToolVisibilityScope through original ToolBindingAuthority::authorize_tool_visibility.
Extension::tool_visibility_scope defaults to None. Original native preflight and
callback entry validate exact owner/registrations; metadata inspection cannot
construct this capability. HookContext.tool_visibility exists only during original
Agent Prompt preparation. External context literals add tool_visibility:None.

NativeToolVisibility::restrict_visible retains requested names inside that scope;
omitted scoped Tools become hidden and outside-scope registrations stay unchanged.
Requests must be bounded/distinct, within scope and retained Toolset, currently
callable and not already hidden. Validation precedes atomic intersection; invalid
requests change nothing. One preparation-local AtomicU32 uses the original 32-Tool
registry bound. Restrictions compose monotonically, so a later Hook cannot restore
an earlier exclusion. Each fresh Prompt preparation resets this temporary mask.

Inspection visible() reads the same mask; registered/callable and original grants
remain unchanged. Original Agent final authority checks run after Hooks, then
build declarations and typed evidence together. Failure/cancellation abandons
preparation-local state. No registry, durable mutation, invocation ledger or grant
owner is added. This is restriction, not unrestricted set_visible replacement.

InstructionHook remains read-only, including trusted direct on_hook calls: it
clears incoming visibility before project. Generic/auxiliary/other-stage paths
remain absent. One original callback, fixed-first order, exact dependencies,
CAS/replay and self-MCP busy refusal remain.

**17 distinct focused tests pass:** core scope/dispatcher 8, instruction units 6,
actual Toolset 1, native activation/restart 1 and original driver 1. The real Agent
scenario proves A declared → B hidden → B restored on fresh preparation → B revoked,
with actual declarations/evidence/guidance, unchanged grants and original no-effect
rejection. The host scenario separately proves capability delivery and fresh
restart capture; stale visibility scope refuses independently of stale Toolset/Route.
It retains ungranted native_probe and makes no new actual-effect claim.

Both strict core cuts, all three strict host cuts, default/minimal CLI, kernel
alloc and original dependency exclusions pass. Counts remain 94/249/1; minimal
retains its two known unused-function warnings. All 14 Rust files and whitespace
pass. Rust/Cargo 1.95.0; pinned 1.98.1 remains unqualified. The initial dispatcher
Result error-type inference failure was corrected; independent review's direct
instruction-port issue was fixed and its six tests rerun. All owned job output
was consumed/ACKed; commands and limits are in the latest plan TODO.

**Git checkpoint:** main, **19 ahead / 0 behind** locally recorded origin/main at
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch or push.
Twenty-one tracked owned paths remain unstaged: 14 Rust and seven docs; owned
index empty. No new files, dependency/manifest/lock, storage or wire changes.
Product 0.15.0 and Store71/conditional archive5/replica6/JSONL2/portableAW2 remain.
Full handoff §12 and Appendix A retain their historical bytes.

**Next bounded executable boundary:** scoped read-only Tool inspection on the
original ToolCall and ToolResult callbacks.

Borrow the existing `specs` vector for the originating provider invocation.
Tool-stage visible() must mean explicit inspection scope intersected with those
actual declarations and current allows_bound; Prompt keeps its prospective
Toolset/mask semantics. Original authority-segment reprojection already replaces
specs before later model work. No new owner, cache or retention table is needed.

Keep visibility mutation Prompt-only. Tool-stage dispatch must neither probe nor
provide tool_visibility_scope: a Hook may handle Tool events and separately
declare a Prompt mutation capability. Generic/direct/auxiliary dispatch remains
unavailable. Qualify a real owner-authored policy that requires a declared
companion capability before permitting a proposed Tool call, including a Prompt
restriction that leaves the companion callable but undeclared. A denied batch
must retain zero intents/effects; a ToolResult projection must preserve its
factual receipt and original result budget. Current revocation still wins.

Tool invocation (`call`) remains a separate open gate. Prompt preparation occurs
before original journal admission and TurnMachine creation; even post-admission
does not authorize arbitrary nested batches. A later invocation consumer must
reuse original prepare_tool → acknowledged ToolStarted → intent_recorded →
current authority → start_effect → factual settlement, with original causal
limits, cancellation and execution ownership. Do not call `Tool::execute` as a new effect path or add a second ledger.

General visibility replacement, wider role ports, complete invocation scopes/
causal budgets and Process ABI3 remain open. ABI2 cannot accept nested ctx calls.
No existing request-cache or mutable Extension State consumer was found; do not
manufacture one to close those gates.

Independent auxiliary selection, admitted old/new overlap, continuation/State
retirement, State values/CAS/migration, broader Route/Context, pipeline/controller
Strategy and full HP-1–3/V1–V7 remain open. Broader workspace/platform/performance
qualification remains unrun. No second commit/push, new worktree, UX/staging
inspection or frozen physical Sandbox change.

## Prior typed instruction Tool inspection checkpoint — 2026-11-30

This prior pre-commit snapshot is now signed in 0897070 as recorded above.

Signed entry HEAD: `e5c25ddee14d43f6e86a03859944221e30165495`
(`feat(harness): expose scoped native tool inspection`), exact parent
`09e28578038ca82dde1eab6493f304fdb2388fdb`, author time **02:41:47 +08:00**.
All 21 owned hashes matched the prior 13-test checkpoint; configured SSH signature
and expected-parent publication verified. Unrelated staging stayed opaque.
That native inspection qualification is signed, not recounted below.

The **uncommitted typed instruction consumer** adds default-absent
InstructionProgram::tool_scope and forwards it through InstructionHook's existing
Extension implementation. InstructionInput::context already supplies the borrowed
HookContext; no new input DTO, constructor or port owner is needed. Original
preflight and per-callback owner/registration proof apply automatically. Preparation
may query the scope but never evaluates project. One original callback/projection,
prefix budgets, cancellation and accepted-history rules remain.

A real program now emits bounded System guidance from visible Tool names:
**A → B → revoked-empty**. Actual requests in both original model rounds retain
one current prefix and exact accepted history/input; authored prefixes stay out of
accepted Turn history. Scoped A/B/C excludes the still-granted hidden registration.
Availability is rechecked after an await; actual declaration evidence and original
whole-batch denial, intent-before-effect and execution assertions remain.

The native activation/Store scenario derives another real prefix from registered
native_probe metadata and its empty visible set. R1/R2, empty Hook selection,
rollback and reconstructed-owner restart preserve exact scope, fixed-first order
and history. Default programs remain unscoped; a foreign program scope refuses
before projection. Generic dispatch strips even an incoming inspection port.
Auxiliary dispatch remains tool-free; this turn does not claim new positive
auxiliary selection/inspection qualification.

**9 distinct focused tests pass:** instruction units 6, actual Toolset 1, native
activation/restart 1 and original shared/attached/MCP driver 1. Both strict core
cuts and all three strict host cuts pass. Default/minimal CLI and kernel alloc
checks pass; minimal retains only the two known unused-function warnings.
Normal dependency counts remain host+harness 94, CLI+minimal 249 and kernel+alloc 1,
with original exclusions. Three Rust files and scoped whitespace pass.
Rust/Cargo 1.95.0; exact commands and fully consumed/ACKed jobs are recorded in
the latest plan TODO. Independent review found no blocker; its scope-getter versus
project documentation ambiguity was corrected.

**Git checkpoint:** main, **18 ahead / 0 behind** locally recorded origin/main at
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch or push.
Ten tracked owned paths remain unstaged: three Rust and seven existing docs;
owned index empty. No new files, manifest/lockfile, dependencies, storage or wire
change. Product 0.15.0 and Store71/conditional archive5/replica6/JSONL2/portableAW2
remain. Full handoff §12 and Appendix A retain their historical bytes.

**Next bounded executable boundary:** explicitly authorized native Prompt Tool
visibility selection, corresponding to DL-200's `ctx.tools.set_visible`.

Keep NativeToolInspection and InstructionProgram read-only. A separately granted,
narrow capability should contribute a bounded visibility proposal to the original
Agent's existing Prompt preparation. Define composition with the retained harness
Toolset explicitly; the initial slice should only restrict that selected set,
never expand it implicitly or create grants. Original final `visible_selected` /
`allows_bound` filtering and ToolDeclarationEvidence construction remain together
after awaited Hooks.

Qualify a real Hook that hides and restores actual provider declarations while
original ToolPolicy grants remain unchanged. Out-of-declaration provider proposals
must still fail before Tool validation, callbacks, intents and effects; current
revocation wins after an await. Reuse the original preparation/admission path,
fixed-first ordering, exact dependencies, CAS and replay. No new registry, generic
scope manager, invocation ledger or Process protocol is needed for that slice.

Tool invocation (`call`), wider role ports, complete invocation scopes/causal
budgets and Process ABI3 remain open. ABI2's locked request/reply cannot accept
nested ctx calls; retain the separately selected ABI3 correlation/re-entry contract
and HP-6 real-process qualification. No existing request-cache or mutable Extension
State consumer was found; do not manufacture one to close those gates.

Independent auxiliary selection, admitted old/new overlap, generalized continuation/
State retirement, State values/CAS/migration, broader Route/Context, pipeline/
controller Strategy and full HP-1–3/V1–V7 remain open. Pinned Rust 1.98.1 and broader
workspace/platform/performance qualification remain unrun. No second commit/push,
new worktree, UX/staging inspection or frozen physical Sandbox change.

## Prior scoped native Prompt Tool inspection checkpoint — 2026-11-30

This prior pre-commit snapshot is now signed in e5c25dd as recorded above.

Signed entry HEAD: `09e28578038ca82dde1eab6493f304fdb2388fdb`
(`feat(harness): retain typed tool declaration evidence`), exact parent
`d9ee39dd8ce0b320247452573a79fc2403fa9b2d`, author time **02:08:33 +08:00**.
All27 owned hashes matched the prior63-test checkpoint before publication;
configured SSH signature and expected-parent publication verified. Unrelated
index entries stayed opaque. Prior evidence qualification is signed, not
recounted in this turn.

The **uncommitted native inspection slice** adds optional
HookContext.tools:NativeToolInspection and default Extension::tool_scope=None.
A trusted host supplies an exact original ToolSelection disclosure subset.
Registered reads return that cached subset; callable intersects current
availability and original ToolPolicy/Envelope; visible also intersects the selected
model Toolset. Callable/visible reads run original allows_bound each time.
Scope and model declaration
are distinct; Hook names and portable metadata confer no authority.

Private borrowed fields retain original actor/registry/policy/live gate even if
public context identity is edited. Builder, registration and native fixed/managed
Hook preparation validate owner/registration proof before publication; dispatch
checks again before callback. Foreign captures and scope-getter panics refuse.
The existing panic/timeout wrapper now also covers synchronous callback creation.
One original on_hook callback, continuation owner and fixed-first order remain.

Only original Agent Prompt preparation provides this port. Its visibility is
prospective; actual provider declarations/evidence still recompute after awaited
Hooks. Generic/direct/auxiliary/other-stage/observation paths expose None.
InstructionHook currently keeps that default. No mutable port, registry, token
owner or Process protocol is added. Metadata reads retain the original32 and
per-registration limits; provider128 KiB remains a separate final declaration gate.

External HookContext literals add tools:None. Fresh execution shares original
ToolBindingAuthority as before; a newly constructed Agent after Store restart
needs fresh captures. Existing selected native Hook activation/restart proves it.

**13 distinct focused tests pass:** core scope/dispatcher6, actual Toolset1,
native activation/restart1 and original driver/participant5. Coverage includes
scoped A/B/C while granted hidden remains excluded, callable A/B vs selected A→B,
revoked-empty, availability and live Envelope rereads, actor pinning, explicit
empty/foreign scopes, generic port clearing and panic handling. Default fixed Hook
receives None; explicitly scoped selected Hook sees ungranted native_probe metadata
without callability. Original provider/evidence/effect assertions remain.

Both strict core cuts and all3 strict host cuts pass. Default/minimal CLI and
kernel alloc pass; minimal retains only its2 known unused-function warnings.
Normal dependencies remain host+harness94, CLI+minimal249 and kernel+alloc1 with
the original exclusions. All14 Rust files and owned whitespace pass.
Initial corrections were a type qualification, a borrowed fixture clone and a
dispatcher fixture with invalid empty Prompt messages; the fixture now uses one
User message without weakening production validation. All owned job output was
fully read/ACKed; exact commands and job receipts are in the latest plan TODO.

**Git checkpoint:** existing main,17 ahead/0 behind locally recorded origin/main
at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch or push.
21 tracked owned paths remain unstaged:14 Rust and7 existing docs; owned index empty.
No new files, dependencies, manifests/lockfile, storage or wire changes. Product0.15.0
and Store71/conditional archive5/replica6/JSONL2/portableAW2 remain. Full handoff §12
and AppendixA retain their historical bytes.

**Next bounded executable consumer:** opt-in Tool scope forwarding through the
existing typed InstructionProgram/InstructionHook adapter.

InstructionInput already stores HookContext privately and exposes context(); no
new input DTO or accessor is needed. InstructionProgram currently only defines
project, and InstructionHook inherits tool_scope=None. Add an optional default
tool_scope method to the program and forward it through the adapter's existing
Extension implementation. Trusted host code supplies the program's exact original
ToolSelection; original preflight, current checks, one on_hook/project call and
auxiliary None behavior remain authoritative.

Qualify a real capability-aware instruction program whose bounded authored prefix
uses inspected visible Tool names across A→B→revoked-empty, checking actual provider
messages and existing declaration evidence. A forwarding-only test is insufficient.
Keep default programs unchanged and preserve instruction prefix/history bounds.

set_visible/call, wider role ports, complete invocation scopes/causal budgets and
Process ABI3 remain open. ABI2's single locked request/reply cannot accept nested
ctx calls; retain separately selected ABI3 scope/correlation/re-entry contracts and
HP-6 dispatcher/real-process qualification. No existing request-cache or mutable
Extension State consumer was found; do not invent one to close those gates.

Independent auxiliary selection, admitted old/new overlap, generalized continuation/
State retirement, State values/CAS/migration, broader Route/Context, pipeline/
controller Strategy and full HP-1–3/V1–V7 remain open. Pinned Rust1.98.1 and broad
workspace/platform/performance qualification remain unrun. No second commit/push,
new worktree, UX/staging inspection or physical Sandbox change. Dated sections
below retain prior checkpoint evidence.

## Prior per-invocation Tool declaration evidence checkpoint — 2026-11-30

This prior pre-commit snapshot is now signed in09e2857 as recorded above.

Signed entry HEAD: `d9ee39dd8ce0b320247452573a79fc2403fa9b2d`
(`feat(harness): activate same-account native route selections`), exact parent
`d3cc03a42a24c44316e7c0451acb62d376182cb5`, author time **01:27:38 +08:00**.
Exactly seventeen prior Route paths and the SSH signature verified; expected-parent
publication preserved unrelated index entries opaque. Prior Route's 33-test
qualification is signed, not added to this turn's count.

The **uncommitted Tool declaration evidence slice** captures a version/count/
SHA-256 value from the actual ordered typed ToolSpec vector during original Agent
projection preparation. Object keys are canonical; list/array order and
host-descriptive effect remain significant. Original 32-declaration/128 KiB
limits remain. Authority-segment rebuilds replace specifications and evidence
together; exact values follow admission, invocation start and factual terminal
records. Segmented admission identity v2 binds the evidence.

Legacy None remains omitted and unknown; an explicit empty declaration has its
own digest. Original Store and JSONL validate ordinal/identity/evidence association,
retain interrupted_unknown recovery and preserve paid settlement semantics.
BudgetJournal forwards complete entries; original actor-queue reply witnessing
checks identity and declarations. No new registry, grants, ledger or cache exists.
This is typed prepared-input evidence, not exact provider wire bytes or proof of
dispatch/charge. Provider adapters normalize the specifications differently.

Reader compatibility is explicit: **Store71 / conditional JSONL2, archive5,
portable AW2 and replica6**. Store71 changes the read contract using the original
migration protocol with empty schema SQL, no DDL or legacy payload rewrite.
JSONL appends its upgrade marker under the original gate before first evidence;
snapshots/forks with evidence use header2. Legacy bytes and prior conditional
export versions remain when evidence is absent. Downgraded formats refuse even
with valid checksum/signature. Replica preserves raw node payloads and hashes;
archive imports retain original private/unverified semantics.

**63 distinct focused tests pass:** core29; Store/recovery/JSONL19;
portable/archive/replica/context compatibility9; original driver/participant/
child6. They cover current-authority selection changes, retries, pre-dispatch
failure, original paid receipt association, unknown recovery, pending JSONL
tampering, compaction/restart, legacy bytes and integrity-valid downgrades.
Strict core cuts, default and routing/pipelines Store, JSONL, portable/resources
Clippy and all three strict host cuts pass. Default/minimal CLI and kernel alloc
pass; minimal retains only its two known unused-function warnings.
Normal dependency counts remain host+harness94, CLI+minimal249 and kernel+alloc1,
with their original exclusions. Twenty-file formatting and scoped whitespace pass.
Every owned durable job's full stdout/stderr was read and ACKed.

Validation corrected two missing None fixture literals and a missing qualified
Turn type during parallel integration. Peer review closed malformed pending
JSONL evidence and changed/dropped Finished evidence on reload. Live Agent
archive fixtures now expect v5; historical fixtures explicitly remove new evidence
before checksumming, retaining independent v1–v4/context-prefix coverage.
No runtime test failed; the intermediate failures were compilation issues.

**Git checkpoint:** existing main, **16 ahead / 0 behind** locally recorded
origin/main at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`; no fetch or push.
Twenty Rust paths and seven existing docs remain uncommitted and unstaged,
with an empty owned index and no new files. Product stays0.15.0; manifests,
Cargo.lock and normal dependencies are unchanged. Full handoff §12 and AppendixA
retain their historical bytes. Exact paths, commands and job IDs are in the latest
[live-plan TODO](../plans/live-programmable-harness-2026-11-28/TODO.md).

**Next bounded foundation boundary:** the host-minted Extension invocation scope
and typed Tool facet contracts needed by a real native callback consumer.
Read API_AND_PROTOCOLS §10 and the HP-1/2 facet requirements before selecting the
smallest executable read/inspection path. Preserve the original ToolRegistry,
ToolPolicy/Envelope, journal and callback owner; a declaration digest is no grant.

The source audit found no executable ctx.tools consumer today. HookContext carries
Turn/identity/continuation provenance but no Tool port. The existing
aw-extensions::ProcessHook only sends ABI-2 prompt/tool.call/tool.result gates and
accepts strict allow decisions. Client::call holds its IO mutex through the reply;
synchronous nested host Tool requests cannot be added to that loop safely.
The separately selected successor ABI3 contract needs disjoint correlation,
host-minted connection/Extension/Agent/Turn/contribution/port/budget scope and
explicit same-process re-entry refusal. Preserve ABI2. Compiled foundation
contracts do not advertise dynamic callback support: HP-6 still owns its expanded
dispatcher, real-process qualification, poison/drain and recovery.

No concrete PrefixContentKey/request-cache or mutable Extension State consumer
exists in the audited production source. Do not invent one to close a checklist.
Broader Tool facets and dynamic registration remain open until their actual
consumer and authority boundary are implemented and qualified.

Cross-account/payer/executor Route changes, participant Route replacement,
pipeline/controller Strategy, broader Context/new mid-Turn admission, State
values/CAS/migration, independent auxiliary selection, admitted overlap,
generalized continuation/state retirement and HP-1–3/V1–V7 remain open.
Pinned Rust1.98.1 and broad workspace/platform/performance qualification remain
unrun. No second commit/push, new worktree or physical Sandbox change; UX and
its staging remain untouched. Dated sections below preserve prior checkpoints.

## Prior same-account native Route checkpoint — 2026-11-30

The following is the prior pre-commit snapshot; Route is signed as recorded above.

`d3cc03a42a24c44316e7c0451acb62d376182cb5`
(`feat(harness): activate checked native toolset selections`), exact parent
`8e8afc447f08fca3fd04a7fe2d8cd37d2e1a7637`, author time **00:30:22 +08:00**.
Exactly nineteen owned paths and SSH signature verified; unrelated index entries
preserved opaque. Existing `main` is **15 ahead / 0 behind** locally recorded
`origin/main` at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch or push.
Prior Toolset's 39-test qualification is signed, not added to this turn's count.

The **uncommitted same-account native Route slice** selects an already-authorized
model through original ProviderAccounts/ProviderSelection. Exact pool/provider
allocations and complete identity except model must agree; both leases validate
against one current owner snapshot. Preparation invokes no provider and publishes
no permission. Wrong/foreign/revoked registration refuses before binding CAS.

SnapshotResolver requires exact declared Route lookup with sticky duplicate/model
conflicts. Metadata remains trusted host attestation. with_route validates existing
AgentOptions before CAS; install alone updates the original frozen selection and
effective model. Unchanged Route refs retain selection/custody/dependencies.
Execution captures and out-of-lock retention hold Route custody. Fresh execution
retains current model configuration without managed Route evidence.

Effective default identity/prompt/step-gated prompt now follow installed Route.
The adopted driver resolves it after activation commands and before the next
Queue claim; explicit participant Input captures remain exact. Native/shared/
attached/MCP activation, replay/rollback and fresh-owner restart reuse original
owners. Fixed host Hooks, current authority and self-MCP busy refusal remain.

**33 distinct tests pass:** 22 core/account/custody, 2 native host, 1 original
driver, 4 participant-authority and 4 Store routing/custody cases. The host records
actual provider/journal models A,A,B,B,A; the driver proves startup A does not
persist into the next B Turn. The new Store case refuses both staged commit and
fresh preparation while a selected routing receipt is unconsumed, then succeeds
after original journal consumption. Existing paid source-revocation and settlement
remain qualified. Five strict core/host cuts, default/minimal CLI, kernel alloc
and three normal dependency cuts pass. Minimal retains only its two known warnings.
Ten-file formatting and scoped whitespace pass; owned output is fully read/ACKed.

Validation corrected one crate-private validator visibility error and an existing
paid-routing fixture that rewound epoch65 without removing schema67–70 additions.
The fixture now removes exact later indexes/projection storage and checks current
LATEST_SCHEMA_VERSION with its matching integer type. Production migrations stay
unchanged. No production Store/schema/wire/manifest/lockfile/normal dependency change.

Seventeen tracked owned paths remain unstaged: ten Rust and seven existing docs;
scoped index empty, no new files. Product0.15.0 / Store70 / existing conditional
archive4 and replica5 / JSONL1 remain. Exact commands and initial failures are in TODO.

**Next bounded executable boundary:** exact per-attempt Tool declaration evidence
through the original invocation journal. DL-200's Typed ToolRegistry/ctx.tools
contract makes visible schema part of model-visible invocation evidence.
The actual producer already exists: the bounded prepared ToolSpec vector passed
to Provider::invoke. Agent currently bounds its JSON serialization to 128 KiB;
ModelInvocationAdmission and InvocationStarted carry identity/ordinal without a
Tool declaration digest. Preserve original registration/grant ownership.

Audit provider schema normalization before choosing the representation. A versioned
digest of the exact typed declaration vector is not automatically exact provider
wire/request bytes. Capture it once from the actual selected vector, carry it
through original per-attempt admission/settlement/readback, and validate immutable
ordinal/identity association. Preserve legacy unknown separately from an explicit
empty-list digest; never reconstruct history from today's registry or grants.
Qualify retries, authority-segment changes, pre-dispatch failures and original
factual charge settlement. Audit Store/JSONL and archive/replica byte/hash/signature
compatibility before evolving persisted evidence. No concrete PrefixContentKey or
request-cache implementation exists in current Rust source; do not invent one or
claim it complete. Broader Extension-scoped Tool facets still need a real consumer.

Cross-account/payer/executor Route replacement, aliases, classifier policy,
participant Route replacement, pipeline/controller Strategy, broader Context/new
mid-Turn admission, State values/CAS/recovery/migration, independent auxiliary
selection, admitted overlap, generalized retirement and full HP-1–3/V1–V7 remain
open. Pinned Rust 1.98.1 and broader workspace/platform/performance qualification
remain untested.

No second commit/push. UX/staging, unrelated work and frozen physical Sandbox
remain preserved. Dated sections below retain prior-turn evidence.

## Prior checked native Toolset checkpoint — 2026-11-30

`8e8afc447f08fca3fd04a7fe2d8cd37d2e1a7637`
(`feat(harness): activate native loop scheduling strategies`), exact parent
`bfcb44277c048c33077f0996fe457eb2cdfead7d`, author time **00:03:31 +08:00**.
Exactly nineteen owned paths and the SSH signature verified; unrelated staging
remained opaque. Existing `main` is **14 ahead / 0 behind** locally recorded
`origin/main` at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch or push.
The prior native loop Strategy slice and its 27-test qualification are signed.

The following checked native Toolset slice is **uncommitted**:

- ToolBindingAuthority captures canonical cached registrations as ToolSelection,
  bounded to 32 names with explicit empty and duplicate/unknown refusal. A private
  registration nonce plus weak original-owner identity prevents equal-looking
  substitution. Capture/specs/revalidation invoke no Tool callbacks or grant lookup.
- SnapshotResolver maps every declared Toolset ref to an exact capture; metadata
  remains trusted native host attestation, with no second catalog or fictional key.
  Original Agent authority/local/current registration checks occur before binding
  CAS. Wrong-owner/dropped preparation is inert; unchanged Arc/custody/dependencies
  remain exact. Restart recaptures from its actual restored Agent owner.
- Provider declarations intersect selection with current availability/grants/Envelope.
  Any undeclared name refuses the complete original proposal batch before Tool
  validation, ToolCall Hooks, intents or effects. Original paired denial receipts,
  current callability, journal and TurnMachine remain. Omission grants/revokes nothing.
- Existing native/shared Control/attached Rust/MCP activation supports Toolset-root
  changes, including identical component graphs. Fixed host Hooks, Route,
  CAS/replay/quiescence and self-MCP busy refusal retain original owners.

**39 distinct tests pass:** 7 binding-authority, 2 typed Hook regressions, 23 read
waves, 2 native host, 1 driver and 4 participant-authority regressions. Five strict
core/host cuts pass warning-free; default/minimal CLI, kernel alloc and three normal
dependency cuts pass. Minimal retains its two known warnings. Eleven-file formatting
and scoped whitespace pass. All owned outputs were inspected and ACKed; no owned
jobs remain running. The real A→B scenario proves mixed-batch denial before
callbacks/effects, unchanged grants and subsequent current revocation. Host tests
prove nonempty→empty selection, foreign-owner refusal, replay/rollback and restart.

The host fixture initially could not name serde_json's public Value type under
harness/service. The existing workspace package is now an aw-host dev-dependency;
unchanged fixture logic passes. Normal graphs were rechecked and Cargo.lock is
unchanged. This is the only manifest change; no Store/schema/wire or normal
dependency change.

Nineteen tracked owned paths remain unstaged: eleven Rust, one test manifest and
seven docs; scoped index empty, no new files. Product 0.15.0 / Store70 / existing
conditional archive v4 and replica v5 / JSONL v1 remain. Rust/Cargo 1.95.0 tested;
pinned 1.98.1 and broader workspace/platform/performance qualification remain open.

**Next bounded Route slice:** an already-authorized model on the same original
account/provider, using ProviderAccounts/ProviderSelection. Preserve original pool,
account/actor/payer/custody/executor/grant identity. Align effective Agent
identity/prompt and per-Turn driver selection; the driver currently holds startup
selection. Never use set_model for inert preparation: its personal-account path can
grant model permission. Do not rewrite participant Inputs or bypass original queue,
routing-receipt and source/current-authority fences. Exact audit and tests are in TODO.

Broader Tool facets and exact durable declaration/schema evidence/request-cache
integration remain open: actual specs reach the provider request, while current
paid-invocation receipts contain no new Tool schema vector/hash. Cross-account and
classifier Route, pipeline/controller Strategy, broader Context/new mid-Turn
admission, State values/CAS/recovery, independent auxiliary selection, admitted
overlap, retirement and HP-1–3/V1–V7 remain open. No second commit/push. UX/staging,
unrelated work and frozen physical Sandbox preserved. Dated sections below retain
prior-turn evidence.

## Prior native loop Strategy checkpoint — 2026-11-29

`bfcb44277c048c33077f0996fe457eb2cdfead7d`
(`fix(context): retain admitted selection across authority segments`), exact parent
`ba2caacaf780c252dd297707d017601aacafbe85`, author time **23:34:26 +08:00**.
Exactly thirteen owned paths and the SSH signature verified; unrelated staging
remained opaque. Existing `main` is **13 ahead / 0 behind** locally recorded
`origin/main` at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch or push.
The prior admitted Context retention slice and its 38-test qualification are signed.

The following native original-loop scheduling Strategy slice is **uncommitted**:

- Immutable LoopStrategy contains validated existing ToolParallelism. Exact native
  keys, descriptors, facade and reader reuse ExtensionRegistry/NativeDefinition/
  StagedRegistry publication and custody. No new loop, budgets or execution owner.
- Coherent snapshot preparation checks every declared Strategy and selects its
  exact native root. Original ToolPolicyLifecycle validation happens before Store
  binding CAS; rejection/drop is inert and installation uses non-failing local apply.
- Changed Strategy/Context/Hooks use the original Agent and adopted driver through
  native/shared Control/attached Rust/MCP. Unchanged references keep complete
  dependencies and unchanged selections keep actual Arc/custody. Route/toolset stay
  exact. Existing replay, authority, quiescence and self-MCP busy refusal remain.
- Actual original-loop execution changes serial reads to two-wide waves. Original
  intents precede effects, receipts retain order, and current grant revocation
  denies the next batch before intents/effects. Original ToolRegistry and
  ToolBindingAuthority remain authoritative.
- Capture and out-of-lock retirement retain Strategy custody. Fresh execution
  inherits current ToolPolicy resource values/shared host lifecycles while carrying
  no managed Strategy handle, pin or custody; it does not restore pre-adoption policy.

**27 distinct tests pass:** 2 core registry, 22 original read waves, 2 native host,
1 configured driver with attached Rust/MCP. Two strict core Clippy cuts and three
strict host feature checks pass warning-free. Default/minimal CLI, kernel alloc and
three normal dependency cuts pass; minimal retains its two known warnings.
Twelve-file formatting and scoped whitespace pass. One final driver fixture
binding-count expectation was corrected; an initial wave job timed out during
Cargo lock/build under a short budget, then passed unchanged. Full owned job output,
including failures, was inspected and ACKed. No owned jobs remain running.

Nineteen owned paths remain unstaged: twelve Rust plus seven docs, including new
`crates/aw-agent-core/src/loop_strategy_registry.rs`; eighteen tracked modifications
and one untracked file, scoped index empty. Product 0.15.0 / Store70 / existing
conditional archive v4 and replica v5 / JSONL v1 remain. No Store/schema/wire,
manifest, lockfile or dependency change. Rust/Cargo 1.95.0 tested; pinned 1.98.1 and
broader workspace/platform/performance qualification remain open.

**Next:** checked native Toolset selection through the original ToolRegistry.
Capture cached specs, exact registration and original authority proof without
Tool callbacks or actor-grant snapshots. Separate model-declared selection from
current callability; undeclared provider proposals must refuse before Hooks/intents/
effects. Omission is not revocation/retirement. Preserve frozen-registration and
same-name replacement fences; do not add ToolLoadout or auto-grant through
register_host_tool. Re-read the actual ToolsetSpec and owners before implementation.

Pipeline/controller Strategy, broader Context/new mid-Turn admission, interrupted
replay, concrete State values/CAS/recovery/migration, independent auxiliary
selection, admitted old/new overlap, generalized retirement and HP-1–3/V1–V7 remain
open. No second commit or push. UX/staging, unrelated work and frozen physical
Sandbox preserved. The dated sections below retain prior-turn evidence.

## Prior admitted Context retention checkpoint — 2026-11-29

`ba2caacaf780c252dd297707d017601aacafbe85`
(`feat(harness): activate checked native context selections`), exact parent
`1a6063bfa57fb7ba786e6b29b0c893e471ce9d0c`, author time **22:56:45 +08:00**.
Exactly eighteen owned paths and the SSH signature verified; unrelated staging
remained opaque. Existing `main` is 12 ahead / 0 behind locally recorded
`origin/main` at `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch or push.

The following continuation is **uncommitted**:

- Original Agent retains the initial selected Context blocks through its active
  Turn. Later provider-authority rebuilds preserve exact wrappers/message IDs,
  order/repeated occurrences and prefix bytes, with one Context callback. Current
  Prompt Hooks and pre/post authority checks remain; no new pending preparation.
- Store privately distinguishes Pending from Admitted context. Ordinary pending,
  auxiliary and pre-Turn Control preflight retain full pending-source/account gates.
  Active Run/model/segment/Control checks prove the exact original Run/prompt and
  authorize its admitted closure. Source, disclosure, releases and accounts remain
  current. Separate pending attachments stay untouched with original target CAS.
- The active-Run harness lookup now accepts existing Session-and-Agent Control
  on append/Submit denial only, preserving exact Run/pin/segment checks and original
  initial admission. The real Control-only participant regression exposed this gate.
- Frozen managed provider-identity changes still refuse. No new public API,
  runtime owner, ledger, Store schema, wire format or dependency is introduced.
- State audit found no existing mutable extension-private consumer. Its declared
  value/CAS/recovery gate stays open, following the existing plan. Configuration,
  history, UI settings and handler ACK cursors retain separate owners.

Next inspect original execution Strategy/Toolset composition and select one actual
native consumer under HP-2E. `aw_policy::Strategy` is not execution Strategy.
Broader Context/new mid-Turn admission, State values/migration, independent auxiliary
selection, admitted old/new overlap, generalized retirement and HP-1–3/V1–V7 remain
open.

**38 distinct tests pass:** 4 participant/revocation, 32 ContextFlow, 1 native
auxiliary and 1 native activation/restart. Two strict core cuts and strict Store
Clippy pass warning-free. Default/minimal CLI pass; minimal retains its two known
warnings. Six-file formatting and scoped whitespace pass. Final participant,
native-harness and strict Store checks include the Control-only lookup correction.
Concrete intermediate failures and exact commands are in the newest TODO checkpoint.
All owned job output was fully read and ACKed.

Thirteen tracked paths remain uncommitted and unstaged: six Rust plus seven docs;
scoped index empty. Product 0.15.0 / Store70 / existing archive v4/replica v5/JSONL v1
remain; no manifest, lockfile or dependency change. Rust/Cargo 1.95.0 was tested;
pinned 1.98.1 and broader workspace/platform gates remain unqualified. No second
commit or push. UX/staging, unrelated work and frozen physical Sandbox preserved.

## Prior checked native Context selection checkpoint — 2026-11-29

The authorized exact-prefix slice is signed as
`1a6063bfa57fb7ba786e6b29b0c893e471ce9d0c`
(`feat(context): preserve exact native context prefixes`), exact parent
`51ce053729da8b50e1f6f09a9dd0e90f88f7df95`. Exactly eighteen owned paths and
the SSH signature verified; unrelated index entries preserved. Existing `main`
is 11 ahead / 0 behind locally recorded `origin/main`
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch or push.
The following native Context selection slice is **uncommitted**.

- Typed ContextProgram keys/descriptors/facades reuse the original ExtensionRegistry
  atomic publication and snapshot lifecycle. Exact registration, interface and
  implementation identity are checked; definitions confer no grants or execution.
- Checked snapshot preparation resolves every declared Context and retains the
  selected native program. Original Agent installation stages it before Store CAS;
  managed selection takes precedence over fixed builder fallback. Full capture,
  source/current authority, bounded projection and original admission remain.
- Changed Context roots and selected Hooks use exact native preparation. Every
  unchanged reference retains its complete dependencies; unchanged Context and
  Hook selections retain their actual handles/custody. Strategy/route/toolset stay exact.
- The original adopted driver resolves a changed Context root even with identical
  component bindings. Original replay, quiescence, CAS and self-MCP busy refusal
  remain. Captured and retiring Context custody stays alive beyond admission locks.

**46 distinct tests pass:** 11 core, 32 ContextFlow, 1 native composition,
1 native admission/restart and 1 original-driver scenario with MCP and attached Rust.
Two strict core Clippy cuts and three strict host feature checks pass warning-free.
Default/minimal CLI and kernel alloc builds pass; minimal retains two known warnings.
Normal dependency graphs preserve host-harness and minimal without Store/SQLite,
and kernel alloc without Store/SQLite/Tokio/core. Eleven-file formatting and scoped
whitespace pass. Full owned job output was inspected and ACKed.
Two test-only assertions were corrected: ephemeral context belongs in provider/Store
evidence, and simultaneous logical Context revisions need distinct graph identities
for the same-component-set root-switch fixture. No production correction was needed.
An initial dependency diagnostic matched `aw-store-jsonl` by substring; exact package
comparison passes. Exact commands and limits are in the latest TODO checkpoint.

Eighteen owned paths remain unstaged: eleven Rust files (one new Context registry
leaf) and seven existing docs; seventeen tracked modifications and one untracked
file, scoped index empty. No Store/schema/wire/manifest/lockfile/dependency change.
Product 0.15.0 / Store schema70 / existing conditional archive v4 and replica v5 /
JSONL v1 remain. Rust/Cargo 1.95.0 tested; pinned 1.98.1 remains unqualified.

Next: select a concrete original State value consumer and owner before implementing
the declared native value/CAS/recovery contract. Keep NativeStateKey owner handles
distinct from StateKey/StateSnapshot values, and inspect DL-200's State contract.
Broader source selection, arbitrary editing/ranges, paid compression, later-segment
semantics, State migration, original Strategy/Toolset composition, remaining auxiliary
selection, admitted old/new overlap, generalized retirement and full HP-1–3/V1–V7
remain open. No second commit/push; UX/staging, unrelated work and the frozen physical
Sandbox remain preserved.

## Prior exact Context prefix checkpoint — 2026-11-29

The authorized selection/discard slice is signed as
`51ce053729da8b50e1f6f09a9dd0e90f88f7df95`
(`feat(context): admit explicit context selection and discard`), exact parent
`5ee840e123c73789c845aba665c86ca2ce4c80ba`. Exactly thirteen owned paths and
the SSH signature verified; unrelated index entries preserved. Existing `main`
is 10 ahead / 0 behind locally recorded `origin/main`
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch or push.
The following exact prefix slice is **uncommitted**.

- `ContextPrefix` and `ContextProjection::with_prefix` select exact bounded
  nonblank UTF-8 prefixes for selected attachment occurrences. All bounds and
  the full selected/discarded partition validate before any movement/truncation.
  Full-length native requests are no-ops; original text identity/source evidence
  and full capture/current authority remain.
- Store schema 70 adds nullable per-occurrence bounds to the existing immutable
  prompt projection row. Legacy full rows keep NULL and original bytes. Admission
  derives bounds from actual prefix text against immutable artifacts, canonicalizes
  full text to absent bounds, and preserves original atomic discard/consumption.
- Readback returns exact supplied text plus optional prefix_bytes for shortened
  occurrences and full original source references. Artifact bodies remain intact.
  ContextBlock/HistoryState/JSONL v1 and the provider wrapper are unchanged.
- Archive v4 and replica v5 carry actual prefix evidence through original
  validation, remapping, signature and immutable collision owners. Full-text
  data retains existing archive v1–v3 and replica v3/v4 serialization/transcripts.
  Changed prefixes, malformed bounds, downgrade and retrofit refuse.

**57 distinct tests pass:** 9 core, 11 Store migration/views, 32 ContextFlow,
3 replica, 1 identity continuity and 1 native harness activation/restart. Three
strict core/Store feature cuts are warning-free; default/minimal CLI builds pass
with minimal's two known warnings. All ten Rust files and the new migration pass
formatting/whitespace checks. Full owned outputs were inspected and ACKed.
A test-only Store listing-method compile error was corrected before the successful
ContextFlow run; no production correction was needed. Exact commands are in TODO.

Eighteen owned paths remain unstaged: ten Rust files, new migration 070 and seven
existing docs (seventeen tracked, one new); scoped index empty. No manifest,
lockfile or dependency change. Rust/Cargo 1.95.0 tested; pinned 1.98.1 remains
unqualified. No second commit or push.

Next: checked native Context-role registration, preparation and live replacement
through the existing registry/resolver and original adopted Agent driver. Preserve
exact unchanged dependencies, fixed host composition, CAS/replay/admission and
current authority. The current program remains fixed native Agent configuration.
Broader source selection, arbitrary editing/ranges, paid compression, later-segment
semantics, concrete State values/CAS/migration, Strategy/Toolset composition,
remaining auxiliary selection, admitted old/new overlap, generalized retirement
and full HP-1–3/V1–V7 remain open. UX/staging, unrelated work and the frozen physical
Sandbox remain preserved.

## Prior explicit Context selection/discard checkpoint — 2026-11-29

The authorized native ordering slice is signed as
`5ee840e123c73789c845aba665c86ca2ce4c80ba`
(`feat(context): execute native pending context ordering`), exact parent
`dc7dce8db1887997fd617de75c443ce0fdb3124f`. Exactly fourteen owned paths and
the SSH signature verified; unrelated index entries preserved. Existing `main`
is 9 ahead / 0 behind locally recorded `origin/main`
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch or push.
The following explicit selection/discard slice is **uncommitted**.

- `ContextProjection::with_discarded(selected, discarded)` partitions the complete
  captured set. At most eight distinct valid attachment IDs; omission without
  disposition, overlap, duplicates and unknown IDs refuse before moving originals.
  Existing `new`/`Default`/`reorder` retain complete-order behavior.
- Shared `apply` selects original blocks and returns explicit discarded originals.
  Agent preparation changes only provider input copies; the original full capture
  and proposal enter existing admission. Full-set pre-callback limits and current
  authority remain, including sources proposed for discard.
- Original Store reauthorizes and compares that full capture, then consumes selected
  blocks and transitions explicit omissions to existing pending `discarded` state.
  Original audit records `context.prompt_discard` with prompt/artifact/attachment IDs.
  Selected-only membership, dependencies and exact order remain atomic with discard;
  later admission failure rolls the transaction back.
- Manual discard remains idempotent through the shared original transition.
  No schema, wire, dependency, registry or live Context-role replacement is added.
  Product 0.15.0, Store schema 69, archive v3, replica v4 and JSONL v1 remain.

**41 distinct tests pass:** 4 ContextProgram, 4 journal capture/admission,
32 ContextFlow and 1 original native harness activation/restart. Three strict
core/Store feature cuts are warning-free; default/minimal CLI builds pass with
minimal's two known warnings. Six-file formatting and scoped whitespace pass.
All owned outputs were inspected and ACKed. Initial Store guard-coercion and test
error-variant failures were corrected; exact commands/results are in the latest TODO.

Thirteen owned tracked paths remain unstaged: six Rust files and seven existing
plan/handoff docs; scoped index empty. No new files, schema/wire/manifest/lockfile
or dependency change. No second commit or push. Rust/Cargo 1.95.0 was tested;
pinned 1.98.1 remains unqualified.

Next: exact per-occurrence projection evidence before bounded truncation. Existing
readback reconstructs full immutable artifact text from IDs, so provider-only
shortening would misdescribe durable evidence. Keep full source provenance while
versioning exact selected bounds through Store, archive and replica owners.
Checked Context-role registration/preparation/live replacement and later-segment
semantics remain open, alongside concrete State values/CAS/migration, Strategy/
Toolset composition, independent auxiliary selection, admitted old/new overlap,
generalized retirement and full HP-1–3/V1–V7. UX/staging, unrelated work and the
frozen physical Sandbox remain preserved.

## Prior native Context ordering checkpoint — 2026-11-29

The authorized durable-order slice is signed as
`dc7dce8db1887997fd617de75c443ce0fdb3124f`
(`feat(context): preserve original prompt projection order`), exact parent
`ac016eb867112b4249c229fafc6a59b581e552b6`. Exactly sixteen owned paths and the
SSH signature verified; unrelated index entries were preserved. Existing `main`
is 8 ahead / 0 behind locally recorded `origin/main`
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch or push.
The following native ordering slice is **uncommitted**.

- Public ContextProgram/Input/Projection/Future provide a fixed native Agent
  program over borrowed original prompt, current identity and authorized pending
  blocks. Construction/history loading are inert. A projection selects every
  attachment node ID exactly once, at most eight; repeated artifacts stay distinct.
- Agent initial preparation requires explicit capture, including empty, and
  validates inputs before awaiting the callback. Shared complete-permutation
  validation moves original blocks without changing text/evidence. Original
  Prompt order, combined budgets and final authority checks remain. Deadline,
  cancellation and panic refusal are covered; later segments skip this program.
- Original Store admission requires capture, reauthorizes and compares original
  pending order before applying the selected permutation to that same fresh
  vector. Original prompt insertion/consumption/durable evidence remain atomic.
  Unsupported journals refuse explicit projections; absent ones delegate legacy
  admission. BudgetJournal forwards the complete native contract.
- Fixed program custody remains with the Agent and its existing fresh-identity
  configuration. Native code is trusted; no independent history/View/source/paid
  port or effect-free sandbox is introduced. Registered Context-role execution
  and live replacement are still separate unfinished integration.

**45 distinct tests pass:** 3 ContextProgram, 4 journal capture/admission,
31 ContextFlow, 1 stable child/BudgetJournal, 5 JSONL recovery and 1 native harness
activation/restart. Strict minimal and routing/planner/reviewer core plus strict
Store routing/pipelines pass warning-free; default/minimal CLI builds pass, with
minimal's two known unused-function warnings. All seven Rust files pass formatting;
scoped whitespace and new-file checks pass. Full owned job output was inspected
and ACKed. Exact commands and limits are in the latest plan TODO checkpoint.

Fourteen owned paths remain unstaged: seven Rust files (one new) and seven existing
plan/handoff docs; scoped index empty. No Store/wire schema, manifest, lockfile or
dependency change. Product 0.15.0, Store schema 69, archive v3 and replica v4 remain;
JSONL TurnJournal v1 remains. No second commit or push.

Next: explicit omitted-attachment disposition and bounded truncation through the
same capture/admission/evidence owners, then checked Context-role registration,
preparation and live replacement. Later authority-segment semantics, concrete
State values/CAS/migration, Strategy/Toolset composition, independent auxiliary
selection, admitted old/new overlap, generalized retirement and full HP-1–3/V1–V7
remain open. Tested Rust/Cargo 1.95.0; pinned 1.98.1 remains unqualified.
UX/staging, unrelated work and frozen physical Sandbox preserved.

## Prior durable prompt-context checkpoint — 2026-11-29

The authorized pending-context capture slice is signed as
`ac016eb867112b4249c229fafc6a59b581e552b6`
(`feat(context): bind pending blocks to original turn admission`), exact parent
`d0b1fd5a25843b7bf2970bdd6652c7adb06f912e`. Exactly fifteen owned paths and the
SSH signature verified; unrelated index entries were preserved. Existing `main`
is 7 ahead / 0 behind locally recorded `origin/main`
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch or push.
The following durable original-order slice is **uncommitted**.

- Original ContextFlow now records at most eight ordered artifact IDs, including
  repeated occurrences and explicit empty, in immutable per-prompt evidence.
  Existing membership remains the dependency/release owner; the distinct sets
  must agree. Original admission writes both in its existing transaction.
- Store schema 69 uses the normal migration lease/epoch path and does not backfill
  legacy order. Existing evidence readers preserve exact order when present;
  old prompts retain unknown order and their original sorted membership.
- Session-tree archive v3 carries a separate PromptProjection record alongside
  unique membership. Import validates and remaps IDs without losing repetitions
  or empty evidence; original private/unverified/reconciliation rules remain.
- Workspace replica v4 carries exact records under original snapshot hashing,
  signed transcript, current authority and writer fencing. Existing prompt
  evidence must agree in both order and presence. Legacy v3 bytes/hash/signatures
  remain when the optional collection is absent. Older readers refuse new versions.
- Original prompt payloads, accepted history, HistoryBase and source disclosure
  remain unchanged. No new execution owner, ledger, component registry or grant.

**51 distinct focused tests pass:** migration/views 10, ContextFlow 30,
archive/export 5, backup 1, replica 3, identity continuity 1 and original native
R1/R2 admission/recovery 1. Strict Store and default/minimal CLI checks pass;
minimal retains its two existing warnings. Eight-file formatting and whitespace
pass. All owned jobs completed with full output inspected and ACKed.

Replica checks exposed two original import prerequisites, both now repaired:
known-user Domain namespace registration before original Agent creation, and
semantic immutable artifact JSON equality on failback. Existing identity owner
handles the first without membership/admin grants; the second retains owner/time/
digest checks and original bytes. Initial failures and exact commands are in TODO.

Current scope: **16 owned paths**, fifteen tracked and one new migration, all
unstaged with scoped index empty. Eight Rust files and seven existing docs plus
schema-69 SQL. Product 0.15.0, JSONL TurnJournal v1, shared Control/MCP, manifests
and dependency graph remain unchanged. No second commit or push.

General ContextProgram still needs explicit omitted-attachment disposition,
selected truncation and later authority-segment projection semantics. Native
Context-role execution, concrete State values/CAS/migration, original Strategy/
Toolset composition, independent guardian/delegated selection, admitted old/new
overlap, generalized continuation/state retirement and full HP-1–3/V1–V7 remain
open. Installed Rust/Cargo 1.95.0 is tested; pinned 1.98.1 remains unqualified.
UX/staging, unrelated work and frozen physical Sandbox remain untouched.

## Prior exact pending-context checkpoint — 2026-11-29

The authorized typed instruction slice is signed as
`d0b1fd5a25843b7bf2970bdd6652c7adb06f912e`
(`feat(harness): add typed native instruction programs`), exact parent
`c36009d031015c3aa643f92ebe0982fe274a0149`. Exactly ten owned paths and the
SSH signature verified; unrelated index entries were preserved. Existing `main`
is 6 ahead / 0 behind locally recorded `origin/main`
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch or push.
The following exact pending-context slice is **uncommitted**.

- Native `PreparedContextBlocks` carries ordered original blocks and optional
  fixed-size `PendingContextCapture`. Explicit empty capture differs from legacy
  absence. Serialized TurnStart stays unchanged.
- Original Agent preparation retains the initial capture across awaited Prompt
  Hooks and submits it once with the optional native harness pin. Unsupported
  captures fail closed; uncaptured journals retain existing begin behavior.
  BudgetJournal forwards both preparation and combined admission.
- Store reads blocks and capture in one authorized transaction. Its fingerprint
  binds Store identity/restore generation, actor/current user mapping, exact
  Session/branch/head/revision and the complete ordered block data.
- Original admission reauthorizes, compares before prompt insertion, then consumes
  that same fresh set. Add/discard and empty-to-nonempty mutations are detected
  despite an unchanged branch revision. Conflict preserves pending/history state
  and permits deliberate fresh preparation on the same Agent.
- Current source, release, audience/model-account, writer, branch and harness gates
  remain authoritative. Capture equality grants nothing. Existing all-block
  consumption and artifact/dependency/derivation ownership remain intact.

**39 distinct focused tests pass:** core capture compatibility 3, full Store
ContextFlow 29, JSONL compaction/recovery 5, retained native R1/R2 admission 1 and
real stable child-Agent/BudgetJournal lifecycle 1. The expanded Store fixture
proves no provider/Run/usage/history/consumption on capture conflict, exact fresh
retry order and once-only consumption. Awaited source revocation and renewal of
an old release remain refused. The wrapper scenario retains original budget,
child identity, continuation and lifecycle behavior. Strict core/Store/affected
libraries and default/minimal CLI builds pass; minimal retains its two existing
unused-function warnings. All eight Rust roots and scoped whitespace pass.
Owned jobs are complete with full output inspected/ACKed; exact commands are in TODO.

Pending scope: **15 tracked owned paths**, eight Rust and seven existing docs,
all unstaged with scoped index empty. No new file, Store/wire schema, manifest,
lockfile or dependency change. Product 0.15.0 / Store schema 68 remain.
UX/staging, unrelated work and frozen physical Sandbox stay untouched.

General ContextProgram subset disposition, durable selected order/truncation
and later authority-segment projection semantics remain open. Omitted pending
rows cannot silently rebase or disappear; current durable associations retain
membership rather than selected projection order. Native Context-role execution,
concrete State values/CAS/migration, original Strategy/Toolset composition,
independent guardian/delegated selection, admitted old/new overlap, generalized
continuation/state retirement and full HP-1–3/V1–V7 remain open. Rust/Cargo
1.95.0 is the tested toolchain; pinned 1.98.1 and broad qualification remain open.

## Prior typed native instruction checkpoint — 2026-11-29

The authorized selected auxiliary Prompt slice is signed as
`c36009d031015c3aa643f92ebe0982fe274a0149`
(`feat(harness): inherit selected auxiliary prompt hooks`), exact parent
`f1ad21c2a40a92c1592bc27ae939f2bc73eedb3c`. Exactly ten owned paths and the
SSH signature verified; unrelated index entries were preserved. Existing `main`
is 5 ahead / 0 behind locally recorded `origin/main`
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch or push.
The following typed instruction slice is **uncommitted**.

- `InstructionProgram` borrows only original prompt text and immutable HookContext
  provenance. `InstructionProjection` contains private ordered owner-authored strings,
  with existing count/per-prefix/total limits and no history or source/View handles.
- `InstructionHook<P>` implements the existing Prompt-only Extension contract.
  It checks the remaining joined context budget before message allocation and moves
  the accepted tail unchanged. Empty output retains the original vector; other
  stages skip the program. Original dispatch validates the authoritative event.
- Exact HookKey, ExtensionRegistry, SnapshotResolver::hook and native activation
  retain original custody. Registration/preparation/adoption do not invoke the
  program. Deadline, cancellation, panic handling, native admission and current
  journal/disclosure authority remain with their existing owners.
- This establishes authored instructions, not general ContextProgram source
  selection or Context-role activation. Native code remains trusted; typed output
  does not prove effect-freedom or grant model disclosure for a View result.

**Six distinct focused tests pass:** five core adapter tests and the real native
R1/R2 admission/recovery scenario. They cover prefix order, accepted-tail identity,
empty/non-Prompt behavior, contribution and residual context bounds, original
deadline, inert preparation, exact provider output and durable-history preservation.
The existing fixed-prefix, unchanged-dependency, empty-selection, rollback/replay,
exact-restart, revocation and lifetime checks remain passing.
Strict core no-feature/combined and host harness-only/service-only/combined cuts
pass, as do strict affected CLI/host/Store libraries and default/minimal CLI builds.
Minimal retains only its two existing unused-function warnings. All three Rust
roots and scoped whitespace checks pass; all owned jobs completed/ACKed.

Pending scope: **10 owned paths**, three Rust (one new) and seven existing docs,
all unstaged with scoped index empty. Source: `crates/aw-agent-core/src/instructions.rs`,
`crates/aw-agent-core/src/lib.rs` and `crates/aw-host/tests/harness_admission.rs`.
No Store/wire schema, manifest, lockfile or dependency change. Product 0.15.0 /
Store schema 68 remain. Host+harness has no normal Store/SQLite dependency;
kernel alloc has no normal dependency. UX/staging and frozen Sandbox stay untouched.

Next: capture the exact authorized pending-context set, including empty, during
original preparation and validate it in the original Turn admission transaction.
Pending add/discard does not advance branch revision; current admission re-reads
and consumes all rows. Qualify that capture before adding subset/order/truncation
semantics, and forward it through BudgetJournal. The latest TODO records the
source audit and existing regression fixture; this capture is not yet implemented.
General ContextProgram retains original ContextFlow provenance and disclosure. Concrete
State values/CAS/migration, execution Strategy/Toolset contracts, independent
guardian/delegated composition, admitted old/new overlap, continuation/state
retirement and full HP-1–3/V1–V7 remain open. Installed Rust/Cargo 1.95.0 is
qualified only for the recorded checks; pinned 1.98.1 and broad qualification
remain open. See the newest TODO for exact commands and final Git/job state.

## Prior selected auxiliary Prompt checkpoint — 2026-11-29

The authorized native State declaration slice is signed as
`f1ad21c2a40a92c1592bc27ae939f2bc73eedb3c`
(`feat(harness): resolve checked native state owners`), exact parent
`044d82d575064e0e5b6a45b24578a2cf0a6a69f7`. Exactly thirteen owned paths and the
SSH signature verified; unrelated index entries were preserved. Existing `main`
is 4 ahead / 0 behind locally recorded `origin/main`
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch or push.
The following selected auxiliary Prompt slice is validated and **uncommitted**.

- The original Agent factory captures its fixed-prefix length in the existing
  auxiliary Hook vector/custody. Fixed Prompt preparation stays in
  `auxiliary_messages` and runs once. Only the selected suffix projects messages
  after original durable auxiliary begin and invocation proof; full-chain
  Side/Title Steps remain intact.
- Nonempty native selection requires public context ending in the original User
  message. Its content is passed verbatim; provider-private continuation is refused
  before callbacks. Existing Prompt validation bounds system-prefix additions and
  preserves every admitted message.
- Original source/context/provider/native admission is rechecked after projection.
  Cancellation, timeout, invalid input and Hook refusal use the original settlement
  path. Empty selection and independent defaults skip projection and message cloning.
- Original input/digest/Before evidence remain immutable. `input_sha256` anchors
  the original request including kind, limits and timeout; it does not archive
  callback output. The provider receives a separate validated projection. No new
  input field, executor API, Store fact/schema or lifetime owner was added.

**Nine distinct focused tests pass:** core auxiliary 6, expanded native Store 1,
fixed Store compatibility 1 and retained native activation/recovery 1. The native
scenario proves fixed-once/selected R1/R2 projection, exact admitted tail/digest,
paused Prompt intent/activation blocking/cancellation, rejected non-User/private
context and attempted original-message rewrite, plus retained paid settlement,
privacy and reopen. Strict core no-feature/combined and affected CLI/host/Store
libraries pass. Default/minimal CLI builds, all three Rust roots and scoped
whitespace checks pass. Minimal retains its two existing unused-function warnings.
Owned jobs are complete with outputs inspected/ACKed. Rust/Cargo 1.95.0; pinned
1.98.1 and broad workspace/platform/performance qualification remain open.

Pending scope: **10 tracked paths**, three Rust and seven existing docs, all
unstaged with scoped index empty. No new files, wire/schema, manifest, lockfile or
dependency change. Product 0.15.0 / Store schema 68. UX/staging and the frozen
physical Sandbox remain untouched.

Concrete State values/CAS/migration still need a real consumer and original mutable
owner. General ContextProgram/Strategy/Toolset contracts, independent guardian/
delegated composition, admitted old/new overlap, state/checkpoint retirement and
full HP-1–3/V1–V7 remain open. The next native Context boundary must preserve
original model disclosure/provenance: a host View result is not automatically
authorized model input. ToolRegistry/ToolBindingAuthority and policy guardians also
retain their existing owners; do not add shadow registries or inherit a requesting
Agent's selected Hooks into its independent policy guardian. See the newest TODO
for exact commands and next-source boundaries.

## Prior checked native State checkpoint — 2026-11-29

The authorized ten-path close-custody slice is committed as
`044d82d575064e0e5b6a45b24578a2cf0a6a69f7`
(`fix(lifecycle): refuse close with retained hook custody`), exact parent
`dfa016aa9a70d592124dba0f7eb4c30a5e4a9cb9`. The SSH signature and exact owned
scope verified; unrelated index entries were preserved. Existing `main` is
3 ahead / 0 behind locally recorded `origin/main`
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. No fetch or push.
The following State continuation is validated and **uncommitted**.

- Native State declarations now compose through the original ExtensionRegistry
  root. `StateContract` identifies logical owner/namespace/key, intended scope,
  stored-value schema and semantic contract; native binding `contract_version`
  remains independent. `NativeStateKey<T>` types the original owner handle,
  preserving future DL-200 value-key/snapshot names and semantics.
- `NativeDefinition::from_arc` retains the application's exact original allocation
  and preexisting Weak custody. Atomic staging, caught-error poisoning, exact
  private registration identity, concrete type and immutable snapshot rules use
  the original root. Registration and resolution invoke no owner/value methods.
- `SnapshotResolver::state` checks exact declared State/reference/revision and
  the host's expected contract. Every declared State must resolve; caught mismatch
  errors reject the whole construction. FrozenComponents retains the original Arc.
- Existing non-Hook references and complete dependencies remain unchanged across
  Hook preparation. Registered-handle withdrawal still requires original
  root/facade/reader/snapshot and Arc/Weak release. Nested state aliases, logical
  users and checkpoints remain the application's responsibility.

**Five distinct focused scenarios pass:** new core State, existing extension root,
existing Hook registry, expanded public frozen preparation and retained native
activation/recovery. Strict core no-feature/combined and host harness-only/
service-only/combined library cuts pass, as does default CLI library Clippy.
Default/minimal CLI builds pass; minimal retains its two existing unused-function
warnings. Six-file formatting and scoped whitespace checks pass. Host+harness has
no normal Store/SQLite dependency; alloc-only kernel remains dependency-free.
All owned job outputs are inspected/ACKed. Rust/Cargo 1.95.0; pinned 1.98.1 and broad
workspace/platform/performance qualification remain open.

Pending scope: **13 owned paths**, six Rust and seven existing docs; twelve tracked
modifications and one new `crates/aw-agent-core/src/state_registry.rs`, all unstaged
with scoped index empty. No wire/schema, manifest, lockfile or dependency change.
Product 0.15.0 / Store schema 68. UX/staging and physical Sandbox remain untouched.

Native declaration equality does not prove actual per-Agent isolation, compatible
mutable writers, current authority or migration safety. No State value port,
expected-sequence CAS, state persistence/recovery, migration or live State replacement
is delivered. Next select and bind the first concrete original value owner through
the existing typed composition and journal/Store authority. Do not repurpose Agent
configuration/presentation settings or invent a generic state/lifetime manager.
Admitted old/new overlap, generalized state/checkpoint retirement, independent
auxiliary selection and full HP-1–3/V1–V7 remain open. Exact commands and next-source
anchors are in the newest live-plan TODO.

## Prior original close custody checkpoint — 2026-11-29

The authorized 34-path auxiliary/continuation baseline is committed as
`dfa016aa9a70d592124dba0f7eb4c30a5e4a9cb9`
(`feat(harness): retain auxiliary admission and hook custody`), exact parent
`fa43de26c3f57bad5912e1d1059cd4555182ad02`. SSH signature verified with the configured
public signing key. Existing `main`; locally recorded `origin/main` remains
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7` (2 ahead / 0 behind). No fetch or push.
The following close continuation is validated and **uncommitted**.

- `actor_owner::Service::hook_custody()` forwards through its original controller's
  current durable writer and exact Runtime binding checks. Terminal retained Actors
  remain inspectable; the Running/Waiting-only RPC gate is deliberately separate.
- Final idle `wait_turn_quiescent()` preserves original Input uncertainty/busy and
  Store Run checks, then refuses nonzero Hook custody. It consumes nothing and does
  not wait on the unrelated Service Turn notifier for original Runtime cleanup.
- Root close still cancels its original Turn and finite Jobs. A custody refusal
  preserves durable Closing/Held and the same live route. Original authenticated
  one-shot cleanup followed by current-revision retry reaches Closed. Stale CAS and
  uncertain Input remain independent refusals; terminal replay remains idempotent.
- The private Session binding helper now shares its sole JSONL caller's feature
  gate, resolving the concrete durable-only strict warning without suppression.

**Five distinct tests pass:** two original-owner close cases, one existing
poisoned-input case, real root close/custody/retry and the original driver with
attached Rust/MCP. Native unresolved/resolved reservations use real public owner
submission/run/cancel and retain truthful provider usage. Strict default and
durable-only library Clippy, default/minimal CLI, three-file formatting and scoped
whitespace checks pass. Minimal retains its two existing unused-function warnings.
All owned job outputs are inspected/ACKed. Rust/Cargo 1.95.0; pinned 1.98.1 and broad
workspace/platform/performance qualification remain open.

Pending scope: **10 tracked paths**, three Rust and seven existing docs, all
unstaged; scoped index empty. No new files, schema, manifest, lockfile or dependency
change. Product 0.15.0 / Store schema 68. UX/staging and physical Sandbox untouched.

Next establish checked native State declaration/handles through the existing
ExtensionRegistry and SnapshotResolver, retaining the original application's state
owner in FrozenComponents. State role metadata currently has no standard typed
State leaf or semantic sharing contract. Keep registration/preparation effect-free;
do not repurpose settings or introduce a generic state store. Actual state CAS,
migration, admitted old/new overlap, broader component contracts and full HP-1–3/
V1–V7 remain open. Exact validation and next-source anchors are in the newest TODO.

## Prior original Hook continuation checkpoint — 2026-11-29

Signed local `main` remains `fa43de26c3f57bad5912e1d1059cd4555182ad02`;
locally recorded `origin/main` remains `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`
(1 ahead / 0 behind). No fetch, commit or push this turn. Preserved Reviewer,
Summary and side/title work plus this continuation slice remain **uncommitted**.

The original Runtime now retains each Agent Hook reservation after one-shot
resolution until the existing receiver guard abandons it. Final verification
checks the retained exact token, writer epoch, original Turn and deadline, plus
current Envelope/cancellation. Another active Turn cannot validate an old ready
response. Actor release also refuses pending or resolved-but-unabandoned Hook
custody; expiry or terminal state alone cannot prove receiver release.

Read-only `HookCustody` now projects deferred messages, unresolved native Hook
reservations and resolved-but-unabandoned reservations from the original maps.
`AgentSessionController::hook_custody()` verifies its writer fence; Runtime checks
owner/Actor generation/Session/epoch. Terminal retained records stay inspectable.
Unresolved includes running callbacks, and resolved does not prove consumption.
Inspection neither cleans up nor grants release; it adds no serialized/wire method.

Trusted `actor_owner::Service::resolve_hook` checks its current SQLite writer and
original Runtime binding before forwarding to the original controller. It exposes
no controller or new wire operation. Existing final consumer authority checks,
cancellation/error cleanup and shared-message pipeline invalidation remain intact.
The supported driver already borrows the original Agent through dispatch; this
strengthens final verification without claiming a demonstrated driver exploit.

The real native driver scenario parks R1 Prompt before any Run/provider call,
publishes/prepares R2 on the same registry, and observes original Input/Queue
custody refusing Store activation and bounded self-MCP activation without resolver
entry. Authentic one-shot resume preserves R1; a later original Turn records R2.
The native activation/recovery scenario proves idle R1/R2 captures retain their
allocations, stale rollback generations cannot execute, and last-capture release
allows collection. General admitted old/new overlap and state retirement are not
qualified by these assertions; existing drain and registry withdrawal rules remain.

**44 distinct tests pass:** original Runtime 18, original controller 24, native
activation/capture/recovery 1 and original-driver attached/MCP scenario 1. Strict
core no-feature/combined cuts, affected libraries and default/minimal CLI pass.
Minimal retains the same two unused-function warnings. All 25 pending Rust roots
pass formatting; tracked and all five new paths pass whitespace checks. Installed
Rust/Cargo 1.95.0 was used; pinned 1.98.1 and broad platform/workspace gates remain
unqualified. Product 0.15.0 and Store schema 68 are unchanged by this slice.

Combined pending scope is **34 owned paths**: 25 Rust, two SQL migrations and seven
docs; 29 tracked modifications and five new files, all unstaged with scoped index
empty. No manifest/lockfile/dependency changes. Owned jobs are complete and ACKed.
Next connect this owner-derived custody view to original lifecycle/close diagnostics
where appropriate. Other retirement blockers retain their original owners; zero
counts do not authorize native unload. Typed component state identity/sharing still
needs a qualified semantic contract before admitted old/new writer overlap; existing
presentation settings are not that owner.
Independent auxiliary selection, selected auxiliary Prompt inheritance, broader
ContextProgram/Strategy and full HP-1–3/V1–V7 remain open. Exact commands and limits
are in the newest live-plan TODO checkpoint.

## Prior side/title Step-admission checkpoint — 2026-11-29

Signed local `main` remains `fa43de26c3f57bad5912e1d1059cd4555182ad02`;
locally recorded `origin/main` remains `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`
(1 ahead / 0 behind). No commit or push this turn. Reviewer, Summary and this
side/title continuation remain validated and **uncommitted**.

`Agent::auxiliary_executor()` captures exact native scope/custody, fixed-host
prefix plus selected Hooks and its original read-only TurnJournal context
validator. Side/Title Before and After are immutable Step gates after original
durable begin. Original source/head/account/provider checks surround awaited work;
cancellation/refusal settles through the original owner with known paid metadata
retained. Fixed auxiliary Prompt preparation stays unchanged. The CLI uses the
factory; empty Default preserves independent policy-guardian/delegated execution.
Title inference changes neither history nor the caller-owned stored title.

The original AuxiliaryJournalHandle now lives in `aw-store/src/auxiliary.rs`.
Original start/terminal facts retain exact target/input/provider/stable actor and
Process incarnation; native facts are local/private. A bounded authorized getter
exposes retained selection and factual settlement. One-shot handles cannot replace
or replay original settlement; a new journal is a separate explicit attempt.
Session usage aggregates do not include auxiliary attempts.

Both harness quiescence predicates retain unfinished target auxiliary intent
without an active parent Turn. **Schema 68** adds two indexes on original facts,
with no new table or execution owner. Original Process recovery appends interrupted
unknown settlement only for dead/fenced owners. Direct mode refuses legacy unowned
intent until authoritative recovery. Admission release does not prove physical
callback retirement.

**14 distinct tests pass:** core auxiliary 6; real native side/title 1; fixed Store
compatibility 1; both index migrations 2; legacy recovery 1; retained native
Summary/Reviewer 2; original native activation/recovery 1. Strict core cuts,
Store/affected libraries and default/minimal CLI pass. Minimal CLI retains two
existing unused-function warnings. Formatting covers all 20 pending Rust roots;
tracked/new whitespace checks pass. Rust/Cargo 1.95.0 is qualified here; pinned
1.98.1 and broad platform/workspace qualification remain open.

Combined pending scope is **29 owned paths** (20 Rust, two SQL migrations, seven
docs): 24 tracked modifications and five new files, all unstaged; scoped index
empty. No manifest/lockfile/dependency changes. Next address overlapping old/new
native closures and continuation/state retirement through original owners.
Independent policy-guardian/delegated selection, selected auxiliary Prompt
inheritance, broader ContextProgram/Strategy and full HP-1–3/V1–V7 remain open.
Exact commands and limits are in the newest live-plan TODO checkpoint.

## Prior Summary target-admission checkpoint — 2026-11-29

Signed local `main` remains `fa43de26c3f57bad5912e1d1059cd4555182ad02`;
`origin/main` remains `f33c8c29219836ad76092e8ccc7b71d10bfed8f7`
(1 ahead / 0 behind). No commit or push this turn. The prior Reviewer slice is
preserved; both Reviewer and the new Summary continuation remain uncommitted.

Managed `Agent::summary_executor()` captures exact native scope/custody and
fixed-prefix plus selected Hooks. Scope belongs to immutable `ContextPlan.target`
Agent/Session/branch, not evidence-source Agents or a parent run. Original source,
release-version, account, disclosure and provider checks remain authoritative.
Generation may still outlive target head movement; application owns its separate
head/revision CAS.

Summary has no earlier admitted parent operation, so managed execution commits
original ContextFlow intent before its first Hook. Begin and settlement are
awaited outside cancellation races. Early Hook failure/cancellation settles empty
output without fabricated provider metadata. Fixed execution retains late begin.
Existing usage counts admitted intent: zero provider calls can still leave an
attempt with unknown usage.

A private local `context.generation_started` fact and
`summary_harness_admission` retain original target/invocation/pin identity under
current plan/source/candidate authority. Final artifact publication requires the
fact and rechecks authority inside its original transaction, preserving factual
paid metadata when output is withheld. Generic events and semantic export omit
the local fact.

Both original harness predicates block target `started` ContextFlow operations
without needing an active Turn. **Store schema 67** adds only two indexes on the
original plan/operation tables; product remains 0.15.0. Authoritative process
recovery fences abandoned work as `interrupted`, releasing this admission hold
while retaining unknown usage and no replay. Physical callback retirement is
not inferred.

**62 distinct tests pass:** core ContextFlow 21, summary hardening 3, Store
ContextFlow 29, native Summary 1, migration/query-plan preservation 1, retained
Reviewer 1, JSONL compaction 5 and native admission/recovery 1. The native scenario
covers same-pin wrong target, early intent/cancellation, source revocation, paid
settlement, target history advancement, stale application, private R1 history
after R2, fixed/manual distinction and interrupted recovery without replay.
Strict core/Store/affected-library checks, default/minimal CLI, owned formatting
and scoped whitespace checks pass. Installed Rust/Cargo 1.95.0; pinned 1.98.1
remains unqualified.

Combined checkpoint: 19 owned paths (11 Rust, one SQL migration, seven docs):
17 tracked modifications and two new files, all unstaged; scoped index empty.
No manifest/lockfile or normal dependency expansion. Next inspect side/title
exact admission through original auxiliary and target owners. General older
closure overlap, continuation/state retirement, broader ContextProgram/Strategy
and full HP-1–3/V1–V7 remain open. Exact commands and limitations are in
[the latest TODO checkpoint](../plans/live-programmable-harness-2026-11-28/TODO.md).

## Prior reviewer Hook admission checkpoint — 2026-11-29

Signed local `main`: `fa43de26c3f57bad5912e1d1059cd4555182ad02`
(`feat(harness): capture exact planner hook admission`), on exact parent
`f33c8c29219836ad76092e8ccc7b71d10bfed8f7`. The Planner commit contains exactly
12 owned paths and its signature was verified. It has not been pushed:
`origin/main` remains `f33c8c2` (1 ahead / 0 behind). The Reviewer continuation
below is validated and remains uncommitted.

`Agent::review_executor()` captures the original parent Agent's exact native
scope, fixed-host prefix plus selected Hooks and retained native custody. All
five existing authority fences and paid begin carry that scope through the
original ReviewJournal. Store validates the exact active parent run alongside
the original policy, objective, joined team/planner evidence, root/deadline and
guardian strategy; a child Agent or latest desired binding cannot substitute.

The original paid transaction adds a private local `review.started` fact.
`review_harness_admission` distinguishes uncaptured, explicit fixed and exact
native execution, checks current original-owner/Session/candidate access, and
retains original parent run/ordinal history after completion. Generic event
pages and semantic export omit this fact. Existing human decisions, immutable
release receipts and factual paid settlement remain on their original owners.

Both original harness quiescence predicates now include review operations in
`admitted`, `started` or `unknown` state. A paid review can outlive its parent
Turn, so parent completion alone cannot release that custody. Settled verdict
and human states do not alone block activation; all other blockers still apply.

Seven distinct focused tests pass: core reviewer 2, real Store native reviewer 1,
Store review recovery 1, existing team review 1, existing planner review 1 and
native admission/recovery 1. The new scenario uses four genuine two-member Team
joins and eight settled children. It isolates same-pin wrong-Agent and R2
refusals, policy/evidence substitution, awaited Before/After revocation, private
history, human approval/release and paid review after parent completion. Final
known usage is 21 input / 15 output over three paid calls, with no replay.
Strict core feature cuts and affected libraries, default/minimal CLI, owned
formatting and scoped diff checks pass. Installed Rust/Cargo 1.95.0; pinned 1.98.1
remains unqualified. Product 0.15.0 and Store schema 66 are unchanged.

Five Rust paths and seven documentation paths are modified and unstaged; no new
files, migration, manifest or dependency changes. This is native SDK/Store review;
the separate PolicyGuardianJournal and CLI/Control/MCP workflows are unchanged.
Next define Summary/ContextFlow's exact target, durable custody and activation
blocker through its original owner. Side/title needs an owned Hook admission seam.
General overlap, continuation/state retirement and the full HP-1–3/V1–V7 exit
remain open. Exact commands and limits are in
[the latest TODO checkpoint](../plans/live-programmable-harness-2026-11-28/TODO.md).

## Signed planner Hook admission checkpoint — 2026-11-29

Signed/pushed `main`: `f33c8c29219836ad76092e8ccc7b71d10bfed8f7` on exact parent
`484c75ccfd0423397211f28f6edbddc17f3053f8`. Remote `main` was verified at that commit.
It contains the preserved ordered-Hook slice, original-driver native resolver,
exact routing admission and their documentation. The planner slice below was
subsequently signed as local commit `fa43de2`; its original validation is retained.

`Agent::planner_executor()` captures the exact native chain, original Agent scope
and custody. Routing and planner share only a small internal capture value.
Scoped PlannerJournal ports check the original active parent run at all existing
fences and paid begin. Current desired selection cannot retarget that source.
The original begin transaction retains budget/state ownership and adds a private
local `planner.started` fact with original parent run and model ordinal.
`planner_harness_admission` checks current original-owner/Session/candidate access
and exact historical coordinates, including after the parent finishes.

Seven distinct focused tests pass: core planner 2, core routing 2, expanded Store
planner 1, retained Store routing 1 and native admission/recovery 1. The planner
fixture isolates wrong-Agent rejection using the same candidate/digest/generation,
proves fixed-prefix order, awaited Before/After revocation, known 7/5 usage,
private inspection and reopen. Strict core feature cuts and affected libraries,
default/minimal CLI checks, owned formatting and scoped diff checks pass.
Installed Rust/Cargo 1.95.0; pinned 1.98.1 remains unqualified.

The planner path is native SDK/Store; no new CLI workflow or Control/MCP method.
Existing active-parent/planner quiescence and auxiliary Defer rules remain intact.
Reviewer admission is now qualified in the current checkpoint above.
Summary/ContextFlow still needs an exact target/custody contract and activation
blocker; side/title needs an owned Hook admission seam. Overlap, continuation/state
retirement and full HP-1–3/V1–V7 exits stay open. Exact commands and limits are in
[the latest TODO checkpoint](../plans/live-programmable-harness-2026-11-28/TODO.md).

## Prior routing Hook admission checkpoint — 2026-11-29

Same `main` HEAD: `484c75ccfd0423397211f28f6edbddc17f3053f8`; all continuation work
remains uncommitted. Routing is now the first auxiliary owner with exact selected
Hook admission. `Agent::routing_executor()` captures its original binding, exact
harness pin, effective ordered chain and native custody. The existing routing
journal rechecks that scope before Hooks and inside original paid admission;
unsupported journals reject managed execution. Fixed constructors remain fixed.

Original routing begin records a private local admission fact. The typed
`routing_harness_admission` read checks original ownership, current Session and
private-candidate authority, and exact attempt/scope consistency. Generic event
pages and semantic sync omit the fact. Historical source provenance remains
separate from actual native admission; no migration or new execution owner.

The real Store scenario passes stale-R2/wrong-Agent refusal before Hooks, retained
R1 ordering, original activation refusal during outstanding routing, explicit fixed
admission, awaited revocation before/after paid work, known usage settlement,
private inspection and exact reopen. Final selected validation passed 21 distinct
tests: core routing 2, Store routing 9, Store pipelines 8, native admission 1 and
delegated routing 1. The original-driver entry baseline passed separately. Strict
core/library/binary cuts, default/minimal checks, all 27 dirty Rust roots' formatting
and scoped diff checks passed. Exact commands and limits are
in the latest [live harness TODO checkpoint](../plans/live-programmable-harness-2026-11-28/TODO.md).

Next: other auxiliary owners need their own exact admission and durable custody.
Summary/ContextFlow, side/title, planner/reviewer, overlapping older closures,
continuation/state retirement and the full HP-1–3/V1–V7 exits remain open. Keep
existing quiescence and Defer rules. L5 only; no commit/push or reserved UX/Sandbox work.

## Prior native resolver checkpoint — 2026-11-29

AW main remains `484c75ccfd0423397211f28f6edbddc17f3053f8` (registered native Hook revisions).
The ordered schema-2 native Hook slice and its trusted original-driver resolver are
uncommitted. The service-only `ordered_hooks` accessor is gated correctly. Focused
adapter/Store tests, strict feature cuts and dependency checks passed before extending
runtime behavior. The native preparation/admission, control/schema and core SDK suite
passed again (30 tests), including empty-suffix rollback, replay, exact restart and
current provider revocation; no speculative rollback correction was made.

`HarnessResolver` produces opaque checked `NativeHarnessPreparation` values. The
original adopted driver resolves changed composition outside admission, rechecks
original replay/current authority/CAS/busy state, then installs through the existing
native path. Unchanged composition and replay skip resolution. The existing driver
scenario now covers real attached Rust and MCP changed-Hook activation, missing/wrong
preparation, a paused resolver losing to a competing activation, rollback, compatible
instructions, and busy/stale/stopped refusal. Fixed host Hooks remain first. Native
Hook/candidate custody is released outside admission; ordinary Turns add no chain clone.

Exact commands, toolchain, validation counts and limits are in the latest
[live harness TODO checkpoint](../plans/live-programmable-harness-2026-11-28/TODO.md).
Installed Rust/Cargo 1.95.0 was tested; pinned 1.98.1 remains unqualified. Actual Store
schema is 66 and product version is 0.15.0; no migration or normal dependency expansion.

Next: define auxiliary exact-admission selection and older-closure/continuation custody
through their original owners before changing those execution seams. HP-1–3/V1–V7,
full retirement and remaining component/public contracts stay open.

The comprehensive handoff preserves all 25 live-harness commits, the three preceding
DL-200 bridge implementations, the cumulative handoff chain and all 143 original
archived plan records. Its recovery sections retain their historical dated meaning;
the current plan and this checkpoint supersede their pending-resolver instructions.
No commit, push, release, reserved UX inspection or frozen Sandbox change in this turn.

Previous Phase-3, Phase-1 and R6 comprehensive handoffs remain historical design/implementation provenance:
- [November 27 late comprehensive](../archive/2026-q4/notes/AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-27-LATE.md)
- [AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-27.md](../archive/2026-q4/notes/AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-27.md)
- [November 27 earlier next-agent prompt](../archive/2026-q4/notes/AW-DL200-PHASE3-NEXT-AGENT-2026-11-27.md)
- [AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-26.md](../archive/2026-q4/notes/AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-26.md)
- [November 26 next-agent prompt](../archive/2026-q4/notes/AW-DL200-PHASE3-NEXT-AGENT-2026-11-26.md)
- [AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-25.md](../archive/2026-q4/notes/AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-25.md)
- [AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-24-LATE.md](../archive/2026-q4/notes/AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-24-LATE.md)
- [AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-24.md](../archive/2026-q4/notes/AW-DL200-PHASE3-FULL-COMPREHENSIVE-HANDOFF-2026-11-24.md)
- [AW-DL200-PHASE1-FULL-COMPREHENSIVE-HANDOFF-2026-11-23.md](../archive/2026-q4/notes/AW-DL200-PHASE1-FULL-COMPREHENSIVE-HANDOFF-2026-11-23.md)
- [AW-DL200-R6-FULL-COMPREHENSIVE-HANDOFF-2026-11-22.md](../archive/2026-q4/notes/AW-DL200-R6-FULL-COMPREHENSIVE-HANDOFF-2026-11-22.md)

Normative R6 design:
- [README](../plans/dl200-unified-jobs-agent-events-2026-11-20/README.md)
- [SPEC](../plans/dl200-unified-jobs-agent-events-2026-11-20/SPEC.md)
- [IMPLEMENTATION](../plans/dl200-unified-jobs-agent-events-2026-11-20/IMPLEMENTATION.md)
- [TODO](../plans/dl200-unified-jobs-agent-events-2026-11-20/TODO.md)

Documentation reconciliation: the previously interrupted source work landed
at signed `a747e78` on exact parent `7b5dae5`. The November 26 comprehensive
handoff preserves all 24 subsequent signed checkpoints and the prior historical
appendix. Independent L5 rerun on that implementation: `cargo test --locked
--offline --all-features --test native_source_rpc -- --nocapture` passed 1/1
(19.82s). No source change or broader phase qualification in this documentation cut.

November 27 documentation refresh: recovered registry work landed at signed
`3c67319` with 116 selected tests passed and strict affected checks green.
The comprehensive handoff preserves all 16 subsequent signed implementation
records since `7ea0980`, the entire preceding handoff verbatim, and the
exact signed implementation TODO. Current pointers only; no new source
change or broader phase qualification in this documentation cut.

November 27 late documentation refresh: all nine first-parent implementation signatures, parent links and exact trees after e56cd92 verified on L5; implementation tip 38c4775, Store v62. The new comprehensive handoff preserves all nine exact deltas, the complete previous comprehensive handoff byte-for-byte and the exact signed active TODO. Non-reserved entry clean; no source change or product test rerun in this documentation cut. Next: semantic dependency-bearing registry compatibility; physical containment/ambient authority remain held.

## Latest local implementation delta — 2026-11-27: protected inherited context selection

Parent `bf6792a81ff747633162ed11b9b9999c32d820cf` (participant ACL
execution), independently signature-verified at entry. Interrupted
previous turn had completed inspection only: non-reserved tree clean,
no interrupted owned edits or running owned jobs. L5 only. Product
0.15.0, Store v62, Git derive recovery v4 unchanged. SPEC §§19.3,
23.1–23.2: structural history and immutable disclosure propagation.

- Original context planner adds explicit `Selection::Inherited` and
  `Selection::InheritedTurns { first, last }` (inclusive exact settled
  Turn endpoints). Exact source Agent branch ID, no local-head override
  and no active Run. Resolve existing inherited base through original
  HistoryGrant and Derive permission; exclude own local audience seals
  and divergent tail. Same stable private actor/Workspace across source,
  backing refs and target. Whole-prefix selection retains semantic
  context blocks; range selects ordered facts between exact endpoints.
  Combined bytes, nodes, source count and dependency budgets unchanged.
- Original verified span reader now checks contiguous ordinal membership
  against the sealed aggregate content digest as well as individual raw
  node digests. Resolve original backing Session/node and author, never
  copy or relabel a fact to the fork. No resealing, public revision
  change, or selection of later source history. Existing node and
  dependency dedup retained.
- Optional immutable `PinnedSource::inherited_history` (original
  grant ID, inherited content/manifest digests) stored in original plan;
  absent on historical/local plans, unchanged serialized old shape.
  Original v62 plan/node disclosure links and artifact-plan FK preserve
  the entire sealed inherited manifest as a reachable DAG child, even
  for a narrow Turn range. Record exact selected fact refs and original
  grant/base identity; union their existing dependencies and the
  original manual-only ceiling. Reuse verifies current exact private
  scope, same original grant/base, backing owner/Workspace, existing
  evidence hashes and release gates and required original manifest DAG
  reachability. Plan/artifact reads use consistent read transactions.
  No recomputation of a missing disclosure link or new release grant.
- Actual configured native source RPC regression exercises six original
  protected Turns, whole/range evidence identity, duplicate selection,
  invalid ranges/branch/head, absent or unrelated base, old local and
  mixed selectors, nested inherited spans with a later divergent manual
  tail, inherited context-import provenance, cross-Workspace and shared
  target refusal, manual edit/exact append replay, post-append sharing,
  export and provider admission refusal. Original prefix/pin remain
  unchanged as fork-local head advances. Previous source claims and
  native recovery owner still execute in the same original fixture.
  Existing local protected manual transfer remains unchanged.

Validation: L5 locked/offline final implementation: History owner 5/5
(2.23s), context unit 2/2 (0.96s), context flow 29/29 (16.50s),
Actor owner 47/47 (38.55s; revalidates prior participant checkpoint),
native-source executable 2/2 (47.04s, one opt-in SQLite fault fixture
ignored). **85 distinct selected tests passed, zero failures, one
ignored.** Initial compile found a Workspace ID type mismatch; fixed
before native qualification. Earlier targeted native success not
double-counted. Strict Store/CLI all-feature/all-target Clippy
`-D warnings`, durable/minimal all-target checks and scoped fmt/diff
passed. Existing profile-specific dead-code warnings remain. Five
historical broad Store failures, full workspace/other-platform/pinned
Nix suites not rerun.

Scope/next: explicit inherited-only protected same-user/same-Workspace
manual import; no mixed local/inherited selection, ordinary unprotected
inherited selector promotion, cross-Workspace transfer, new provider
release, paid summary, next-prompt, portable export or broader audience.
No new schema or grant; original retained grants/spans and v62 manifest
FKs remain the authority/provenance owners. Future history retention
must preserve reachable grant/base pins. Physical Process containment
and never-managed ambient first-source authority retirement remain
held. Next independent gate: protected resource/View metadata or
broader independently authorized source/provider disclosure, only with
a reviewed actual policy; final atomic ExtensionRegistry remains
Phase 5. No UX/frozen changes, push or repin. Phase 3 underway.

## Previous local implementation delta — 2026-11-27: exact participant Agent ACL execution generation

Parent `d511720c446023a362a1a15613d5a1150a4f24ff` (semantic
SourceDriver replacement), independently verified signed at entry.
Non-reserved worktree clean at entry; L5 only. Product 0.15.0,
Store v62, Git derive recovery v4 unchanged.

- Explicit source-free Actor participant admission now intersects original
  Session membership/audience/Submit or Control authority with the
  canonical Agent ACL permission and exact existing `access_generation`.
  No new ACL, group fanout, account, tool or source grant. Host admission
  pins the generation in immutable Input/Control and AuthoritySegment
  evidence; context fingerprint domain v2 and exact Runtime segment
  fingerprints cover it. Historical missing-pin facts still decode and
  remain factual, but cannot authorize new participant dispatch. No
  migration, rewriting or old-binary compatibility claim. Keep optional
  participant-only evidence boxed in the segment (identical serde shape)
  rather than inflate every JournalEntry; no allocation for absent
  owner-only evidence. Strict Clippy initially exposed this layout
  regression; corrected all-target Clippy passed.
- Original SQLite Input Prepared/Accepted/Dispatching and the preclaim
  check revalidate the exact pin. Owner-bound participant Run admission
  and its initial journal segment match the current original Dispatching
  receipt: branch/head/revision, writer epoch, Turn, prompt digest,
  identity and segment evidence. Reuse original bounded dispatch
  resolver; no second Input owner. Control checks pin at Prepared and
  Accepted; exact canonical Agent/Turn target, accepted boundary ID and
  segment fingerprint match. Runtime stages the candidate privately and
  holds its original lock through the short Store acceptance callback;
  only a successful commit exposes pending Control. Rejected acceptance
  does not publish or consume a segment. Crash/ambiguous custody remains
  inspectable; no automatic retry.
- Original journal checks current exact participant segment and Agent
  generation inside the existing transaction for segment start, model
  admission, invocation start and tool intent/revision. Projection and
  dispatch checks use a consistent read transaction with original
  provider/context/Session disclosure gates. Original account and Tool
  authorization and independent source ceilings remain separate.
  Admission does not claim continuous revocation of an effect already
  dispatched; factual paid/Tool terminal receipts remain journalable
  after the newly fenced Agent ACL revocation.
- Actual midflight regression exposed a pre-existing projection bug:
  singleton/wave Tool records were appended in memory before journal
  acknowledgement. Publish them only after acknowledgement so a denied
  intent cannot be invented as an interrupted effect. Ambiguous writes
  still require exact original receipt reconciliation; no suppression
  of original receipt mismatch. The initial Actor suite was 46/47
  because of this bug; corrected targeted rerun and full Actor suite
  passed. First binary-filter compile matched zero tests, not counted.
- Real Actor fixtures prove legacy Session-only denial, group ACL
  revoke/regrant with unchanged Agent public revision/legacy audience,
  stale accepted Input cannot claim/pay, missing historical generation
  refusal, private-context independent release gate, same-Turn
  participant provider attribution and fresh Control takeover. Revoke
  between Prepared and Accepted denies original generation and leaves
  no pending Runtime segment; next valid Control keeps the same next
  ordinal. Revocation during Bob's second paid call prevents the next
  tool, preserves both paid invocation receipts (7 input, 2 output
  tokens), original first tool and factual failed Turn.

Validation: L5 locked/offline final representation: Actor owner 47/47
(39.52s), Core 103/103 (+1 ignored benchmark), Store Actor Input
2/2, Session participation 3/3, exact group revision 1/1, staged
Input 1/1, history owner 5/5, Store original receipt integrations
`aw_p6_10` 26/26 (22.11s), context flow 29/29 (18.33s), actual
native-source executable 2/2 (46.86s; one opt-in fault fixture
ignored). **219 distinct selected tests passed, zero failures, two
ignored.** Targeted regression and prior successful pre-layout
runs not double-counted. Strict Core/Store/CLI all-feature/all-target
Clippy `-D warnings` passed after the layout correction. Durable
and minimal all-target checks passed with existing profile-specific
dead-code warnings; scoped rustfmt/diff passed. Five historical
broad Store failures, full workspace, other-platform and pinned
Nix suites not rerun.

Scope/next: this qualifies the explicit owner-bound, source-free legacy
participant Actor route, not arbitrary legacy web/direct-append,
cross-Domain/group-owned execution, broader source-bearing participant
authority, new provider share policy or continuous revocation/kill of
started effects. Other legacy Session/audience revocation recovery
and general shared/provider effects remain independent gates. Physical
Process containment/never-managed ambient first-source retirement stay
held; no new environmental proof. Next independent Phase-3 gate:
protected inherited-span selection or broader independently authorized
manifest-preserving context transfer, without treating read permission
as release. Final atomic ExtensionRegistry remains Phase 5. No UX/frozen
changes, push or repin. Phase 3 underway.

## Previous local implementation delta — 2026-11-27: semantic dependency-bearing SourceDriver replacement

Parent `06d3d99aa9b49b835c3fb4fb1f849e5adf2fe57b` (late
comprehensive documentation); previous implementation `38c4775`.
Both entry signatures independently verified, non-reserved entry clean.
L5 only. Product 0.15.0, Store v62, Git derive recovery v4 unchanged.
SPEC §§25.6–25.7 and the quiescent registry cut at `3c67319`.

- Existing binding, checkpoint and construction owners now visit borrowed
  exact retained artifacts; diagnostics aggregate the same schema pins,
  including closed/retired-but-retained records. Managed materialization
  scans use the original Applied/attachment descriptor and binding,
  checking existing release evidence. Unresolved construction visits
  original typed capture/restore/derive/attachment inputs alongside the
  immutable named recipe, not a guessed current source or path.
- `SourceDriverCompatibility` is an explicit trusted native contract:
  candidate validates previous implementation/configuration and every
  retained artifact. `SessionStore::replace_compatible_source_driver`
  accepts only the same concrete native type, exact driver identity and
  schemas covering each retained pin in both implementations. The scan
  runs under the existing sole Store owner, process/maintenance and
  immediate SQL fence, inside the original staged registry CAS after
  exact current handle/revision and implementation-idle checks. The
  exact validated candidate is the one published. Failure leaves
  registration unchanged; no durable writes, new authority, receipt
  conversion, external effects or recovery-required status clearing.
  Original generic replacement and removal remain dependency-free;
  any active/hazard source mutation custody still refuses maintenance.
- First actual consumer: GitSourceDriver with the same compiled native
  type and same canonical configured trusted Git executable path,
  exact supported schemas, and real retained semantics. Reuse
  materialization identity parser, canonical anchor roundtrip plus
  owning checkpoint ID, original capture v1/v2, restore v3 and derive
  v4 recipe decoders (prepared identity/fields checked), exact original
  input and managed target/cleanup binding checks. No Git execution
  or discovery of persisted locators during validation. Existing live
  physical proof/approval at effect owners and Store-open schema
  recovery-required gate remain unchanged. Same path is configuration
  equivalence, not a new executable integrity or physical availability
  proof.
- Extend existing actual Git fixtures and original Host lifecycle,
  including failed publication/hazard refusal, explicit recovery, live
  and weak user/stale revision refusals, different configured executable
  and malformed same-schema artifact rejection, unchanged original
  registration after refusal, then one-revision replacement while real
  bindings, anchors and restore cleanup custody remain. Exact replay
  and subsequent restore/cleanup still use original owners. Git decoder
  checks include legacy v1 capture, v2 capture, v3 restore and v4 derive;
  missing input, altered prepared identity, mismatched anchor/input and
  cleanup target are refused.

Validation: L5 locked/offline Core all-feature library 103/103 (+1
ignored benchmark), Git repository 33/33, Store maintenance 1/1,
checkpoint 4/4, construction receipt 1/1, exact source-binding
restart 1/1, Host Git lifecycle 1/1 (167.31s), actual native-source
executable integration 2/2 (46.95s; one opt-in fault fixture ignored).
Total 146 distinct selected tests passed, zero failures, two ignored.
The initial source-binding module filter matched zero tests and is
not counted; exact restart test subsequently passed. Strict core/Git/
Store/Host all-feature/all-target Clippy passed; durable and minimal
all-target checks passed with existing profile-specific dead-code
warnings. Scoped rustfmt/diff passed. Five historical broad Store
failures and full workspace/other-platform/pinned Nix suites not rerun.

Scope/next: no cross-type/ABI/hot reload or changed Git executable
compatibility claim. No dependency-bearing removal. Active/hazard
unresolved custody stays held even when its recipe can be decoded;
legacy missing typed input or ambiguous semantics remain refused.
No general cross-version startup semantic upgrade proof; retain
existing Store-open behavior. Next substantial independent Phase-3
gate from late comprehensive §5: legacy participant ACL/access_generation
dispatch or broader independently authorized protected View/provider
or context transfer; final atomic ExtensionRegistry remains Phase 5.
Physical Process containment and never-managed ambient first-source
authority retirement remain blocked; no new environmental evidence.
No UX/frozen changes, push or repin. Phase 3 underway.

## Previous local implementation delta — 2026-11-27: manifest-preserving private manual context transfer

Parent `ff12f14cbd429b6fc3c5713df3e3eaf7ec0c1c10` (typed protected
Views); resumed eight retained interrupted owned files. Completed
the original context/history owner path, not a new context service.
Published AW main `0f9807f4`, dotlink `85ceccc1`, frozen
`576d0a1a` unchanged. L5 only; Store **v62**, product 0.15.0,
Git recovery v4 unchanged.

- Migration 062 adds immutable FK links from context plan and
  committed context node to the original disclosure DAG. Artifact
  provenance follows its actual stored plan FK, never JSON-supplied
  IDs. Existing schema/migration lease blocks older binaries from
  treating newly transferred data as ordinary unprotected context.
  No new grant, fact store, history executor or duplicated manifest.
- Exact selected local evidence of protected source custody:
  same stable active user, same Workspace, private destination
  including legacy/Agent ACL and draft readers. Verify evidence
  hashes/current reads and source-use releases at existing context
  owner; union original causal source/legacy/Event/materialized
  manifests and exact selected facts in history owner; original
  source_actor_v1 ceiling retained. Require actual protected
  provenance from each protected source Session, not an inferred
  grant or a new root from mere ownership. Restored source Agent
  with an empty inherited manifest is eligible for local evidence;
  nonempty base dependencies remain conservatively refused.
- Add manual-only source_context_manual_v1 root in that same DAG,
  enforcing original actor-private read/share ceiling and separately
  holding model/provider dispatch. Manual import/edited artifact,
  exact original target append only, no active sibling Runs, atomic
  node link with existing dependency/head/publication transaction.
  No next-prompt, rebase, new-Session/fork application, compaction or
  model generation from protected plans. Exact applied replay inert.
  Old unlinked plans/artifacts cannot acquire permission retroactively
  when their source Session becomes protected.
- Session ceiling includes carried context nodes; history sealing and
  Event publication union linked manifests over exact ancestry,
  preserving protection through compaction/descendant history and
  exact history fork. History/share/legacy/participant/draft gates
  use original current stable principal checks. Existing portable
  archive/workspace export gates still deny protected content.
  Model/summary admission checks manual-only marker in local,
  inherited and Event-carried roots. No independent provider
  release inferred; no new model execution or redaction.
- Actual native-source executable fixture produces real protected
  Git/native Turns through original Tool/Run custody; ordinary
  checkout additionally qualifies private plan/manual edit/append,
  shared-destination refusal, no paid summary journal, exact replay,
  protected read and fresh exact history fork, refused expansion/
  export and journal begin before any new Turn is recorded.
  Linked checkout's original recovery still executes. No fake
  source claim inserted for the positive transfer. Dedicated helper
  reuses existing fixture instead of a second native setup.
- Existing synthetic pre-v62 downgrade fixtures drop the two new
  empty tables before rebuilding their old epochs; do not weaken
  production CREATE/epoch checks.

Validation: L5 locked/offline: actual native executable source
fixture including new transfer and linked checkout recovery 1/1
(62.44s), context_flow 29/29 (22.55s), history owner 5/5 (3.48s),
v60-to-v62 ordinary migration 1/1 (1.15s), context/materialized
2/2 (1.17s), exact application CAS 1/1 (0.74s), source binding
restart 1/1, checkpoint owner 4/4 (3.80s), construction receipt
1/1, Sandbox grant restart 1/1, Vault grant restart 1/1.
All 47 distinct selected tests passed. Strict Store/CLI all-feature/
all-target Clippy, durable/minimal all-target checks (existing
profile-specific dead-code warnings) and scoped fmt/diff passed.
Five historical Store failures and other executable suites not
rerun. No previous-binary downgrade runtime test for v62; the
existing exclusive migration lease and exact version gate remain.

Scope/next: same-Workspace actor-private manual append and exact
history reuse only. Protected inherited-prefix selection, generalized
model/provider release, cross-Workspace context sharing, portable
manifest-preserving archive/replica transfer and independently
approved redaction remain gated. No full workspace/Nix/other-platform
qualification. Physical Process containment and never-managed ambient
authority retirement remain blocked. Next substantial independent
gate: semantic dependency-bearing registry compatibility or the
remaining extension composition. No push/repin/UX/frozen changes.
Phase 3 underway.

## Previous local implementation delta — 2026-11-27: typed protected View leaf and resilient resource reads

Parent `386d8772cc1d42241ca5ad3a222fd8528fbc5821` (configured
empty-baseline tasks); clean non-reserved entry. Published AW main
`0f9807f4`, dotlink `85ceccc1`, frozen `576d0a1a` unchanged.
L5 only; Store v61, product 0.15.0, Git recovery v4 unchanged.

- SPEC §§25.6–25.7: add the first final typed ViewRegistry leaf in
  aw-agent-core, reusing StagedRegistry, NativeDefinition and the
  existing immutable publication reader. Typed View<Resource, Query,
  Output> registration/lookup, optional wire codec, exact registry
  and revision handle, bounded names/results, CAS publication and
  quiescent removal. No Store, grant, resource ownership or model
  admission in the definition registry. Native values need not
  serialize; wire adaptation occurs only at the presentation boundary.
- Configured stdio agent_get, sandbox_get and checkpoint_get accept
  bounded unique include names. Valid unknown names produce per-View
  `extensions[name]={status:"error",code:"unknown"}`, not a failed
  resource read. Preserve old Sandbox `sources` core selector.
  Malformed/duplicate include remains a protocol error. Preserve
  core frame bound and reserve bounded errors for all requested Views
  before admitting results; oversized View output fails independently.
- First actual typed consumer `aw.source_metadata` on Sandbox and
  Checkpoint get: authorized core read first, then existing independent
  private metadata approval and Store exact source identity projection.
  Recheck exact snapshot equality, current actor/Project/Store and
  retained anchor/binding decision; hold original approval lease
  through result encoding. Only explicitly approved opaque source
  identity/version values; no raw path, retention/recovery descriptor,
  materialization, provider secret or grant. Missing/stale selection
  denied, unavailable lease/read or changed snapshot isolated. No
  independent approval => denied. Agent has no such source View.
- Preserve existing configured legacy inline identity output when the
  explicit source View is not requested; the requested View returns
  identities only under extensions, never duplicates the core. Legacy
  optional source enrichment failure falls back to redacted core;
  checkpoint_list also reads authorized core page first and requires
  exact same page before enrichment. Explicit initial invalid host
  approval configuration still fails startup, not a weaker trust input.
- Test staged typed/native/wire lifecycle, cross-registry/stale handles,
  quiescent removal, bounded individual and total frame failure,
  actual core ACL and configured protected View success/missing/denied/
  stale/locked cases in Store-backed host regression and actual
  compiled stdio subprocess. No new runtime/source authority, schema,
  history or effect path.

Validation: L5 locked/offline: typed View registry 1/1, bounded host
projection 1/1 (0.25s), CLI metadata/restore 1/1 (0.68s),
configured Git lifecycle 1/1 (101.51s), actual native-source
executable pair 2/2 (46.96s). All six distinct selected tests
passed. The initial CLI unit compile caught a moved fixture value
and an unused import; corrected and reran. Strict all-feature/
all-target Clippy for aw-agent-core and aw-cli passed; durable
and minimal all-target checks passed with existing profile-specific
dead-code warnings. Scoped rustfmt/diff checks passed. Previously
qualified opt-in empty-baseline SQLite fault fixture and five
historical Store failures not rerun.

Scope/next: fixed trusted host definition installation, first read-only
protected metadata consumer. Full root ExtensionRegistry composition,
additional typed Resource kinds/product Views, arbitrary extension
loading, schema-pinned wire queries and any View admission into model
or durable context remain independent work. No View output admitted to
history/model context here. Legacy protected archive/workspace export
and context transfer retain existing fail-closed gates; next implement
manifest-preserving same-authority transfer using the original
DisclosureManifest and history/share owners, not portable authority
inference. Physical Process containment and never-managed ambient
first-source authority retirement still blocked by L5. No full
workspace/other-platform claim, no push/repin/UX/frozen changes.
Phase 3 underway.

## Previous local implementation delta — 2026-11-27: configured task-only empty-baseline restore

Parent `1135f256fac232552ea241431b9bcbc8c79d7461` (explicit cross-Project
captured restore); independently verified signature and exact non-reserved
entry with four retained interrupted owned files. Completed that slice,
rather than replacing its owner or restarting previously qualified work.
Published AW main `0f9807f4`, dotlink `85ceccc1`, frozen `576d0a1a`
unchanged. L5 only; Store v61, product 0.15.0, Git recovery v4 unchanged.

- Original task-only baseline receipt owner handles an explicitly
  selected existing empty private root for a live history-only or
  empty Auto checkpoint. One original InitialTask encrypted custody,
  Prepared before task write, exact baseline digest, atomic history/ACL/
  Agent/Sandbox/Pending/Applied. Source-free ordinary admission (Open),
  never activation, model dispatch or implicit source grants. No new
  schema, receipt, layout creation or operation-owned directory.
- Add exact configured receipt entry points for empty-baseline task
  inspection, publication and abandonment. Reuse existing task-only
  owner and transition logic; require original request fingerprint,
  same original source/destination Project and empty selected binding
  digest, not an independently selected nonempty baseline or captured
  source effect. Recovery requires exact current binding digest and
  original ciphertext, never rewrites missing custody. Applied replay
  returns current authorized original Agent without probing the root.
  Abandon discards only unpublished task; Rejected replay inert.
- Existing authenticated stdio `--agent-checkpoint-restore-root` admits
  optional private initial task only on workspace builds with a
  reconstructable saved controller SessionBinding. Compare the entire
  configured binding to saved metadata; unsaved context/profile changes
  and unsupported feature profile refuse new task work. Taskless
  behavior unchanged. The existing host pin/empty/layout authority
  check is retained through Store publication; physical aliases and
  non-cooperating access remain independent trusted host exclusions.
- Offline `checkpoint-restore --agent-baseline-controller <canonical Agent>
  --agent-rpc-request --agent-task-stdin --agent-recover|--agent-abandon`
  selects the original controller's durable template and the original
  empty-baseline root (positional, instead of Git approval file).
  Original task, title, checkpoint and optional Project literal match
  exact receipt. Recovery-only namespace; no new operation on missing
  receipt. Abandon does not inspect or remove the supplied root.
- Lower grouped checkpoint regression covers wrong task/Project/layout,
  exact replay/recovery, preserved encrypted custody and nonempty
  baseline receipt refusal. Correct prior stale taskless assertion in
  configured metadata/restore test.
- Add dedicated actual executable regression in
  `tests/native_source_rpc/empty_baseline.rs`. Fixture-only SQLite CLI
  trigger fails final Applied receipt after real task write, without a
  production fault hook. Explicitly run this test with `--ignored`
  because it needs the SQLite CLI. The fixture is private/disposable and
  changes SQL only while the AW owner is stopped. Verify exact original
  task delivery to Pending custody, empty Auto Unknown recovery,
  changed task/layout refusal, original encrypted identity, and
  abandonment preserving unrelated file/directory and prior Input.

Validation: L5 locked/offline final revision: explicit empty-baseline
executable fault fixture 1/1 (10.34s), Store checkpoint owner 4/4
(8.86s), CLI source metadata/restore 1/1 (0.99s), native-source
executable pair 2/2 (48.34s). All eight distinct selected tests passed;
the fault fixture is normally ignored only because it requires
`sqlite3`, and was executed explicitly. The initial integration
compile caught a missing SessionBackend import and unused imports;
corrected and cancelled only that superseded build, then reran.
Strict all-feature/all-target Clippy for aw-cli/aw-store/aw-host,
durable and minimal all-target checks (existing profile-specific
dead-code warnings), scoped rustfmt/diff and executable help passed.
No full workspace, pinned Nix or other platform claim; five historical
Store failures not rerun.

Scope/next: private same-Project empty baseline task host route only,
workspace-enabled offline recovery. Cross-Project empty baseline,
inherit/custom task ACL and other source effects remain independently
gated. No physical containment or ambient first-source retirement
promotion. L5 lacks effective capabilities and writable delegated
cgroup. Next substantial independent gap: protected Views and
manifest-preserving transfer/export; retain current independent source
and provider disclosure ceilings. No push, repin, UX or frozen Sandbox
changes. Phase 3 underway.

## Previous local implementation delta — 2026-11-27: explicit cross-Project captured-source restore

Parent `933398622c9b17b12e32bf6db53c09a2d1576257` (configured
task-bearing captured restore), verified clean non-reserved entry.
Published AW main remains `0f9807f4`, dotlink `85ceccc1`, frozen
`576d0a1a`. L5 only; Store v61, product 0.15.0, Git recovery v4 unchanged.

- The never-managed ambient first-source transition was investigated,
  not promoted. Legacy activation creates native tools/Process/Job
  runtime and a journal; the Store owner lock, held admission, Run
  quiescence and registry ToolBindingAuthority revocation do not prove
  all previously issued ambient adapter/external descendant handles
  are permanently retired. Keep `observe_managed_in` refusal intact.
  No effective capabilities/delegated writable cgroup on L5; no new
  lifetime tracker or paper-only physical proof. Proceed with the
  independent explicit cross-Project restore gate instead.
- Same Store and Domain, private destination, complete original captured
  SourceSet. Optional `destination_project` in private version-1 restore
  approval must exactly equal the original literal request Project;
  absence retains old implicit source-Project semantics. No approval
  paths or authority supplied by RPC. `aw checkpoint-restore --agent-project`
  selects an explicit canonical destination; omission keeps existing
  fingerprint. A previous reader rejects unknown fields rather than
  silently granting cross-Project access.
- The explicit destination must be the authenticated RPC controller's
  current Project, and source checkpoint remains its original immutable
  owner. Implicit restore still requires source Project=current Project.
  Reject wrong controller/destination before dispatch; exact Applied
  replay requires current destination view, no approval reopening or
  materialization. Original Store requires source View/Derive/Share
  for cross-Project history, destination owner/Project writer and
  manifest audience preflight before planning and in final publication;
  original Git host independently pins actual repositories, retained
  anchors, destination and complete physical layout through settlement.
  Explicit cross-Domain restore refused before planning.
- No new source grants, automatic activation or history/queue owner.
  Optional task uses original encrypted InitialTask, semantic digest,
  Prepared receipt and Pending publication. Exact destination remains
  part of original recovery/abandonment semantics. Changed/missing
  destination refuses; no context-selected rematerialization.
- Extend existing actual executable fixture with two real Projects,
  independent destination controller layout/approval, old-approval and
  wrong-controller refusal, implicit and inherited-access refusal, exact
  captured contents, held Agent, no task/grant when omitted, absent-
  approval terminal RPC and CLI replay. Original cross-Project
  task-bearing Prepared restore staged through Store/driver, fresh retry
  refused, changed/missing Project rejected in offline recovery/abandon,
  exact CLI inspection publishes original Sandbox and one Pending Input.
  Actual separately created Domain and destination Project with valid
  matching approval refuses cross-Domain CLI restore before any
  materialization.
- Fix stale taskless assertion in previous configured Git lifecycle
  regression (empty task is invalid; valid initial task is now allowed).
  No production changes outside the restore host adapter and CLI flags.

Validation: L5 locked/offline configured CLI Git lifecycle 1/1
(102.18s), stdin 1/1, namespace 1/1, Store checkpoint owner 4/4
(2.70s), history owner 5/5 (2.33s), executable integration 2/2
(47.54s final). All 14 distinct selected tests passed. Initial
expanded executable 1/1 (64.58s), then final added actual cross-Domain
refusal and reran both integrations. Strict aw-cli all-feature/
all-target Clippy, durable/minimal all-target checks (existing
profile dead-code warnings), executable CLI help and scoped
rustfmt/diff checks passed. No full workspace, pinned Nix or other
platform validation; five historical Store failures not rerun.

Scope/next: same-Domain cross-Project private captured restore with
explicit host approval is qualified, not cross-Domain, participant/
shared source execution, inherit/custom ACL host route or implicit
destination switching. Physical Process containment/never-managed
ambient first-source transition still require genuine permanent
authority retirement. Next independent gate: task-bearing configured
empty-baseline restore or broader protected Views/manifest transfer.
Semantic dependency-bearing registry replacement, extension and physical
cleanup gates remain. No full workspace/other-platform claim. Phase 3
underway; no push, repin, UX or frozen Sandbox changes.

## Previous local implementation delta — 2026-11-27: configured task-bearing captured-source restore

Parent `1f5ff72ebd61361218a2459a54ff57790500296f` (actual
maintenance/constructor executable gate); independently verified signature
and clean non-reserved entry. Last published AW main `0f9807f4`
(origin/main unchanged), dotlink `85ceccc1`, frozen `576d0a1a`.
L5 only. Store v61, product 0.15.0 and Git recovery v4 unchanged.

- Promote optional initial task on the existing independently approved
  captured-source restore CLI and authenticated stdio port. The original
  Store/host restore constructor already supports task digest, encrypted
  InitialTask custody, Prepared-before-effect, atomic fresh Agent/Sandbox/
  history/ACL/Pending/Applied publication, exact inspection and abandonment.
  Remove only the taskless host restriction; same default source Project
  and private access remain required, no implicit grants, activation,
  task execution or new authority/receipt. No new schema or owner.
- `aw checkpoint-restore --agent-task-stdin` reads 1..65536 exact UTF-8
  bytes without NUL from stdin before taking the exclusive Store lock;
  preserves whitespace/newlines and does not expose task text in argv.
  Omitting the flag preserves the original taskless request fingerprint.
  Recovery/abandonment of task-bearing original RPC/CLI invocations must
  supply the exact original task bytes; changed/missing task refuses
  before physical work. No task text or encrypted payload reference
  added to the public restore result.
- Extend the actual maintenance executable fixture: fresh task-bearing
  RPC restore, reject empty task and unsupported destination/access
  selection, same-ID changed-task refusal and terminal CLI replay without
  approval. Original Prepared task+captured Git restore performed through
  Store/driver then marked Unknown; fresh retry refused, wrong/missing
  task recovery denied, exact offline recovery publishes original
  candidate with one held Pending Input. Original task-bearing
  abandonment removes only unpublished materialization; exact Rejected
  replay inert and fresh retry refuses. No fabricated recovery owner or
  claimed subprocess-kill proof.
- Preserve the original fresh RPC restore's Pending Input and held
  Agent through final release, protected empty layout, reattachment,
  original grant status and retention maintenance. Ordinary admission,
  activation and queue claim refuse; original task is not sent to the
  provider during construction, inspection or maintenance. Separately
  qualify independently authorized native source activation with exact
  current Sandbox/Agent/grant pins: the actual
  source-aware stdio owner opens only after explicit grant revision
  zero and exact held Agent revision approval. The loopback provider
  receives the original UTF-8 task including its newline, issues only
  the approved read tool over the restored named checkout, and sees
  the captured contents. The original queue fact settles with the same
  request/payload digest, exactly one recorded Turn, and the next step
  is idle. No task or grant inherited from the checkpoint.

Validation: L5 locked/offline: bounded task stdin 1/1 (0.01s),
original namespace 1/1, Store checkpoint owner 4/4 (2.61s),
Host Git lifecycle 1/1 (185.23s), actual executable integration
2/2 (39.52s). All nine distinct selected tests passed. Initial
integration reached the final native activation but failed on the
fixture's invalid `--tools-mode ro` spelling; corrected to
`read-only`, reran both executable integrations successfully.
Strict aw-cli all-feature/all-target Clippy, durable/minimal
all-target checks (existing profile-specific warnings), scoped
rustfmt/diff and executable help checks passed. Five historical
Store failures, full workspace, pinned Nix and other platforms
were not rerun.

Scope/next: configured isolated same-Project/private captured-source
restore with optional task; general cross-Project restore, inherit/custom
host ACLs, empty baseline task-bearing host route, shared/participant
execution and other physical authority/cleanup gates remain held.
No production physical Process containment promotion: L5 has no effective
capabilities or writable delegated cgroup. Next select never-managed
ambient first-source authority retirement or another substantive
independent gate (e.g. cross-Project source/history authority).
Dependency-bearing registry replacement, protected Views/manifest
transfer and extension gates remain. Phase 3 underway; no push, repin,
UX or frozen Sandbox changes.

## Previous local implementation delta — 2026-11-27: actual construction and maintenance stdio executable gate

Parent `26e1d8ed010095adde4318a853fa722db20e45fd` (held
source-only empty Sandbox); independently verified signature and
clean non-reserved entry. Last published AW main `0f9807f4`
(origin/main unchanged), dotlink `85ceccc1`, frozen `576d0a1a`.
L5 only. Store v61, product 0.15.0 and Git recovery v4 unchanged.

- Close the previously pending real maintenance/constructor stdio
  subprocess gate. Extend the existing native executable integration
  target with one grouped lifecycle in
  `tests/native_source_rpc/maintenance.rs`; leave the original native
  direct/linked source execution fixture unchanged. One independently
  selected ordinary local controller, actual compiled AW executable,
  private isolated Git fixture, real SQLite owner lock, private
  versioned approval files, real stdio JSONL transport and no model
  call. The ephemeral loopback listener receives no connection.
- Verify constructor/retention/source setter capability advertisement
  is off by default, enabled only by the relevant flags; reject path
  parameters, duplicate connection IDs, foreign Project selection,
  task-bearing captured restore and semantic request-ID reuse.
  Actual RPC capture of a separate held source Agent, retained
  captured restore, standalone versioned baseline and mutable-parent
  derivation publish exact owners and distinct expected Git contents.
  Capture/restore/create/derive replay across cold subprocesses with
  absent approval paths returns the original authorized result.
  Offline capture replay requires explicit recovery-only RPC namespace.
- Qualify actual offline constructor recovery: original Store
  Prepared baseline candidate executes a real Git restore, deliberately
  marks Unknown before publication, then ordinary fresh stdio retry
  refuses and `aw sandbox-create --agent-rpc-request --agent-recover`
  inspects/publishes that exact candidate. Subsequent RPC replay returns
  its single revision. The interruption is staged through the original
  Store/driver owner; no subprocess kill/fault-injection hook claimed.
- Real configured source setter removes final binding of the restored
  held Agent and reattaches through the v61 protected-empty gate.
  Legacy activation remains denied while empty. Original offline
  attachment replay and stale final-release replay preserve the new
  checkout/revision. Update stale `--agent-sandbox-source-approval`
  help to describe isolated unused or managed held-Agent layouts.
- Real retention capability cannot retire a live checkpoint or close
  a live Sandbox; explicit logical retirement/closure does not remove
  Git retention. Wrong checkpoint/revision refuses. Actual closed
  Sandbox maintenance subprocess sees independently edited checkout,
  returns needs_inspection, preserves contents, old source binding and
  unresolved source barrier, and denies same-layout Agent creation.
  After independently restoring exact original contents and reopening
  the owner, reconcile original closed revision before checkpoint
  retention. Prove both cleanup effects and terminal replay across
  subsequent subprocesses, including unchanged sibling worktrees,
  original source Agent and controller, held restored Agent and no
  grant. Actual responses redact origin/layout paths, source identities,
  materialization, captured commit and retention ref. Original repository
  HEAD/index and live dirty contents survive.
- No new production owner, durable fact, schema, provider or Process
  runtime behavior. Existing sealed authority/recovery semantics stand;
  this is executable transport qualification, not a new containment
  proof or general shared/participant activation promotion.

- The full headless protocol group exposed a pre-existing flaky
  cross-lane assertion: live reader queries can interleave with the
  serialized constructor lane. Preserve exact dispatch count and order
  within each lane, without imposing a false inter-thread ordering.
  No dispatch code changed.

Validation: L5 locked/offline headless protocol 8/8 (0.02s),
recovery namespace 1/1, configured setter owner 1/1 (17.92s),
actual executable integration 2/2 (62.99s final run). All 12
distinct selected tests passed. Initial standalone maintenance
fixture passed (23.54s); module move needed the SessionBackend
trait import, strict Clippy identified two avoidable clones and
initial broad headless run exposed the scheduling assertion;
corrected and reran final affected integration/protocol and strict
aw-cli all-feature/all-target Clippy successfully. Durable/minimal
all-target checks passed (existing profile-specific dead-code
warnings). Scoped fmt/diff checks passed. Prior five historical
Store failures and full workspace/pinned Nix/other platforms not
rerun.

Scope/next: L5 still has no effective capabilities or writable
delegated cgroup; production reviewed physical Process containment/
dispatch remains priority when a real backend becomes available.
Otherwise select a substantive remaining independent gate (e.g.
never-managed ambient first-source transition needs proof of retirement
of every existing live legacy execution authority, or task-bearing
captured restore). Broader protected Views/manifest transfer,
cross-Project restore, shared/participant source execution, semantic
dependency-bearing registry replacement, physical cleanup and
extension gates remain. No full maintenance process-kill proof, no
arbitrary shell, no thaw of frozen launcher. Phase 3 underway.
No push, repin, UX or frozen Sandbox changes.

## Previous local implementation delta — 2026-11-27: held source-only empty Sandbox and first reattachment

Parent `d027435a048ec0fcfa1117304780f2ea3db2692c` (held-Agent
attachment/partial release), independently verified signature and
non-reserved clean starting tree. Last independently verified
published AW main `0f9807f4` (origin/main unchanged), dotlink
`85ceccc1`, frozen `576d0a1a`. L5 only; product 0.15.0 and Git
recovery v4 unchanged. Store v61 (see migration below).

- Complete the previously managed isolated held-Agent final-source
  removal and source-free reattachment boundary in SPEC §25.4.
  Existing Project-owned observation accepts a bound managed
  source-bearing layout or an already protected empty layout with
  the original held-source fact. Remove the now-unnecessary
  Materialize/Release observer distinction; attachment still checks
  exact absent/occupied name and release still selects an actual
  retained binding. Exact held Agent/Session/layout/writer/aliases,
  retained child/backing, Run/hazard/Input/Control/queue quiescence,
  and complete source claim checks are unchanged. First attachment
  to a never-managed bound ambient Agent remains refused.
- The original managed final release under a live whole-layout
  physical approval proves the actual named checkout and layout
  released; atomically publishes the original release event with
  `held_source_boundary: true` only for the final binding of a bound
  Agent. The flag is immutable provenance for that Sandbox identity,
  not a source binding, grant or another state/receipt owner.
  An unused Sandbox's original final release does not mint it.
  Old grant pins become unusable; no automatic admission or source
  authority. Pending Input, history and Agent revision are unchanged.
- Original Store legacy execution gate denies both the exact
  bound Agent (including after closure) and any known exact-path
  open source-only layout alias even with no rows. Legacy ambient
  selection, bind_auto and closure share the same boundary; close
  checks original source-protected quiescence and owner mode.
  Native/Process source execution already requires the nonempty
  exact approved set. No source-unaware fallback. Closed empty
  Sandbox does not reserve an unrelated new layout indefinitely,
  but its original bound Agent stays protected.
- Reuse the existing attachment receipt and first-source layout
  reservation for reattachment from protected empty. Unknown
  reattachment cannot release ambient admission, close the Sandbox,
  or replan; exact original recovery can publish a new pin. Neither
  old partial/final release replay nor old source grants follow the
  reattached name. Independent configured Git and separate-controller
  source setter retain their whole physical layout approval, origin,
  store generation and exact revision fencing. CLI help reflects
  final removal without implying ambient reactivation.
- Security compatibility: a v60 writer cannot understand this
  authority fact. Advance Store epoch to 61 through the existing
  transactional source-schema migration/lease with one partial
  `commit_log` index for the immutable flag. No new table, altered
  receipt schema or synthetic source row. Prior releases and
  ordinary source-free layouts remain unchanged; do not manually
  downgrade the epoch. Existing exact-version direct open and
  backup-restore admission continues to apply.
- Grouped real Git lifecycle extends the prior attachment/partial
  release test. Retain Pending Input; refuse active final-release
  claim; physically release last managed code checkout with exact
  independent approval and empty parent proof. Observe source-only
  empty Sandbox and deny ordinary Agent opening, legacy activation,
  new same-layout Session, and old source grant. Restart and replay
  original final removal. Prepare/execute first-source reattachment
  using exact RPC invocation, mark Unknown, prove protected empty
  remains inert and close/fresh retry refused, restart and inspect
  original candidate. New pin publishes once; both prior removal
  replays preserve newly restored checkout. Existing Store migration
  regression reconstructs v60 without new fact and verifies ordinary
  source-free creation/activation and unchanged snapshots across
  v61. Actual previous executable migration/refusal verification is
  separate from the Rust fixture.

Validation: L5 locked/offline: Store Sandbox owner 5/5 (2.93s),
checkpoint owner 4/4 (2.76s); expanded configured CLI Git lifecycle
1/1 (104.01s); Host real Git lifecycle 1/1 (167.67s); configured setter
1/1 (17.31s); Actor lifecycle 3/3 (56.66s); actual native executable
1/1 (34.87s). All 16 distinct selected tests passed. Separately, the
actual prior signed-checkpoint AW executable created a disposable
v60 Store, rebuilt current executable migrated it to v61, and old
executable refused the upgraded database with the expected unsupported
schema/application-ID error; v61 unchanged after refusal. Actual
release CLI help, strict affected all-feature/all-target Clippy,
durable/minimal all-target checks (existing profile-specific dead-code
warnings), and scoped rustfmt/diff checks passed. The historical five
Store failures, full workspace, pinned Nix and other native platforms
were not rerun.

Scope/next: final removal + first reattachment of an already managed
isolated held-Agent named-child Git layout, not a retrofit of a
never-managed ambient bound Agent, automatic source-free opening or
new public Sandbox mode field. Shared/participant execution and
partial/scratch/non-exact physical cleanup remain held. L5 still has
no effective capabilities/writable delegated cgroup; prioritize real
production-reviewed physical Process containment/dispatch when
available, otherwise qualify actual maintenance/constructor stdio
subprocess or another independent gate. Never-managed first-source
transition requires separate live legacy authority retirement proof.
Dependency-bearing registry replacement, task/cross-Project restore,
wider protected Views/manifest transfer and extension gates remain.
Phase 3 underway; no push, repin, UX or frozen Sandbox changes.

## Previous local implementation delta — 2026-11-27: held-Agent managed attachment and partial source release

Parent `5d879ab4a6721eb332de567567427732723c1a0f` (held isolated
Agent managed replacement), independently signature/parent verified.
Non-reserved paths clean on entry; no outstanding durable jobs.
Last independently verified published AW main `0f9807f4` (local
origin/main unchanged), dotlink `85ceccc1`, frozen `576d0a1a`.
L5 only. Store v60, product 0.15.0, Git recovery v4 unchanged.

- Extend the original Project-owned managed mutation observation with
  a typed Materialize/Release distinction. Bound mutation is available
  only when the exact already-managed layout stays source-bearing:
  materialization requires at least one existing binding; release
  requires more than one. Attach/replace still select the absent/
  occupied name independently. Reuse the existing isolated exact
  Session/Agent, held admission, other-branch/alias/shared-custody
  exclusion, Run/hazard/Input/Control/queue quiescence and writer
  checks. No ambient root reinterpretation or Agent rebind. The
  first-source and final-source transitions remain unused-only.
- Original attachment/replacement Prepared receipt, exact old+incoming
  complete source mutation barrier, driver inspection, abandonment,
  continuation and atomic publication are unchanged; every observation
  now uses the same managed-source gate. Partial release retains the
  original whole old source set and exact release fact/claim through
  actual independently authorized removal and atomic binding
  publication. Reconcile Unknown only against the original descriptor
  and revision. The same held Agent/closure semantics permit factual
  settlement without opening admission. No new durable state, grant,
  schema, replay ledger or lifetime owner.
- The existing configured offline Git and authenticated source setter
  owners consume these operations with their original complete
  physical approval fences. The RPC controller's own layout stays
  excluded; it can target a separate approved held Agent's Sandbox.
  CLI help reflects the expanded scope. Other source/layout/credential
  authority is not inferred.
- Preserve exact unaffected source pins, Agent/history, Pending Inputs
  and sibling filesystem edits. An attachment does not expand a grant
  over the old bindings; that subset remains independently meaningful,
  while the original source-aware runtime still requires the complete
  approved set. A grant pinning a removed source is unusable, and a new
  same-name binding revision never inherits the prior pin. No automatic
  grant revocation/reissue, opening or live remount.
- Extend the existing configured real Git lifecycle fixture, not a
  parallel fixture family. A real Pending Input survives. An active
  incoming-source claim refuses attachment; execute the original
  prepared attachment then explicitly mark Unknown and reopen the
  Store. Ordinary RPC retry refuses and exact offline recovery uses
  the original RPC invocation. Original code-only grant remains a
  one-source subset; explicit new complete-set grant pins both.
  Partial release of an independently edited checkout refuses and
  retains the entire old source barrier; restore its exact contents,
  reopen and reconcile original release via the configured setter.
  Preserve the edited sibling, original Agent and queue. Final release
  of the remaining bound source refuses before approval. A fresh
  configured reattachment has a new revision and exact old removal
  replay does not touch it or revive the old grant. Restore replay
  continues to return the current Agent snapshot, including the
  separately accepted Pending Input revision.

Validation: L5 locked/offline final source: Store Sandbox owner 4/4
(2.48s), checkpoint owner 4/4 (3.14s); Host real Git lifecycle 1/1
(170.25s); configured setter 1/1 (19.25s); expanded configured CLI Git
lifecycle 1/1 (102.04s); Actor lifecycle 3/3 (64.23s); actual native
executable 1/1 (39.12s). All 15 distinct selected tests passed.
The initial CLI lifecycle run also passed before extending the same
fixture with fresh reattachment/release replay. Strict all-feature/
all-target Clippy for aw-store/aw-host/aw-cli, durable and minimal
all-target checks (existing profile-specific dead-code warnings),
actual executable version/help and scoped rustfmt/diff checks passed.
Previous five historical Store failures, full workspace, pinned Nix
and other native platforms were not rerun.

Scope/next: held isolated managed named-child Git layout, attachment,
replacement and partial release only. First/last bound transitions
need an explicit source-free/ambient admission boundary; no promotion
from an empty row set or automatic source-unaware fallback. General
shared/participant, partial/scratch/non-exact physical cleanup and
broader independent source/provider authority remain held. The L5
execution environment still has no effective capabilities or writable
delegated cgroup; production reviewed Process containment/dispatch
remains the priority when a real backend can be qualified without
thawing the frozen launcher. Otherwise select the remaining
source-free transition contract or actual maintenance/constructor
subprocess gate. Dependency-bearing registry replacement, task/cross-
Project restore, wider protected Views/manifest transfer and extension
gates remain open. No new live source-aware activation proof beyond
existing integration; configured bound mutations use the actual
setter/owner, not a newly executed full stdio maintenance subprocess.
Phase 3 remains underway. No push, repin or UX/frozen changes.

## Previous local implementation delta — 2026-11-27: quiescent held-Agent managed source replacement

Parent `e56cd92bed01f75e0f7f4469a8bc2533a7eb6d47` (documentation
checkpoint over signed registry implementation `3c67319`). Revalidated
both signatures, exact refs and non-reserved clean starting state.
Last independently verified published AW main `0f9807f4` (local
origin/main unchanged), dotlink `85ceccc1`, frozen `576d0a1a`.
L5 only. Store v60, product 0.15.0, Git recovery v4 unchanged.

- Priority review: the original Process owner does not yet provide a
  production-qualified closed-descendant Linux backend for this route;
  L5's execution environment has no delegated writable cgroup or
  effective capabilities for that qualification. The strong frozen
  Sandbox launcher is not a permitted implementation change. Select
  the independent bound-Agent structural mutation slice instead of
  weakening the Process proof or adding another fixed-command fixture.
- Implement the conservative managed replacement subset of SPEC
  §25.4. The existing Project-owned managed source observation
  accepts an occupied, exact, nonempty managed layout with precisely
  one Agent bound to it and admission held. Require its immutable
  Session layout/digest, Project and Sandbox identity; refuse additional
  branches, other exact-path Sessions, open Sandbox aliases and shared
  materialization custody. Original unused-layout restrictions still
  apply to attachment and release. No general rebind or live remount.
- Reuse the original Actor queue claim quiescence check for unresolved
  Input/Control, active Turns and hazards; additionally refuse Claimed
  or Accepted queue facts (including the pre-Run/ACK gap). Pending
  work has no execution custody and remains untouched. Retain the
  original layout/run/hazard checks and old-plus-incoming complete
  source mutation barrier. Carry the bound Agent identity in the
  in-memory observation compared at claim/inspection/publication; no
  new receipt, schema, authority or lifetime owner.
- Every original replacement preparation, re-observation, inspection
  and restart continuation uses the same gate and original recovery
  descriptor. The existing source barrier fences source-aware opening
  and dispatch. Hold admission throughout; no automatic grant or
  activation. Agent closing/closed with held admission can still settle
  an original Prepared replacement while the Sandbox remains open;
  closure cannot strand physical custody. Sandbox close remains fenced
  by unresolved source claims. Unknown effects are inspected, never
  silently retried.
- Publication changes only the selected binding and Sandbox revision
  through the existing CAS/event owner. Unaffected binding, layout,
  Agent identity/revision, history, queue and prior grant facts are
  preserved. The old grant cannot authorize the new binding revision;
  require explicitly reissued current authority. Existing offline
  configured Git replacement route and CLI help use the original
  owner. No new RPC or shared/participant activation claim.
- Grouped regressions extend existing real owners, not new fixture
  families. Store original queue claim/cold restoration verifies
  Pending allows quiescence and Claimed refuses before Run. Configured
  CLI Git lifecycle: held bound Agent, active source claim refusal,
  bound attach/release refusal before planner, actual old checkout
  removal then Unknown, unchanged logical binding and fenced retry,
  restart and explicit continuation, exact one-revision publication,
  old grant denial and explicit new pin, unchanged Agent and queue.
  Host real Git lifecycle: two managed sources and Pending task;
  physical replacement, original queue deletion and Agent close,
  Sandbox close refused until settlement, unaffected source unchanged,
  original replacement publication after Agent closure and subsequent
  Sandbox closure.

Validation: L5 locked/offline final source: Store Sandbox owner 4/4
(2.24s), checkpoint owner 4/4 (2.53s), original claimed queue/cold
restore 1/1 (1.97s); Host real Git lifecycle 1/1 (168.30s); CLI configured
Git lifecycle 1/1 (88.78s); Actor lifecycle library 3/3 (57.38s);
native executable integration 1/1 (35.08s). All 15 distinct selected
tests passed. Initial binary-only Actor filter matched zero tests;
corrected to the library target and counted only its actual three.
Strict all-feature/all-target Clippy for aw-store/aw-host/aw-cli
passed; durable/minimal all-target checks passed (existing feature-
specific dead-code warnings). Scoped rustfmt and diff checks passed.
Previous five historical full-Store failures not rerun; no full
workspace, pinned Nix, or other-platform qualification claimed.

Scope/next: this is an isolated, held, exact managed replacement
subset, not general bound-Agent structural mutation. Bound attachment
and partial/final release, shared/participant source execution,
partial/scratch/non-exact physical cleanup, and actual maintenance
stdio subprocess qualification remain pending. Prioritize actual
production-reviewed Process containment/dispatch with original
source/Actor/Tool/Vault authority and lifetime; if that boundary is
unavailable, select the next substantive independent structural or
host gate. Dependency-bearing registry replacement still needs
explicit semantic compatibility; broader protected Views/manifest
transfer, task/cross-Project restore and extension gates remain open.
Phase 3 is not complete. No push, repin, frozen Sandbox changes or UX
work.

## Previous local implementation delta — 2026-11-27: quiescent SourceDriver and VaultProvider maintenance

Parent `05e552380b56d457fbb2860e28769ad7f29064b4`; last independently
verified published AW main `0f9807f4`, dotlink main `85ceccc1`, frozen
`576d0a1a`. L5 only. Recovered the interrupted eight-file unstaged
registry/Store slice on its exact parent; no unrelated staged work,
no other source-authoring host. Store v60, product 0.15.0, Git recovery
v4 and frozen release unchanged.

- Reuse the original typed leaf and private StagedRegistry CAS
  publication. SourceDriver remove/replace and VaultProvider withdrawal
  require exclusive registry ownership, including absence of readers.
  Reader weak owner pins preserve existing publisher-drop semantics;
  registration handles pin identity, not active implementation custody.
  NativeDefinition shares the existing implementation Arc through a
  small ownership cell: check exact Arc uniqueness (including escaped
  Weak users) at maintenance; no guard during actual native invocation.
  A lookup acquires only that short implementation-cell lock, not a new
  global runtime owner. Stale/foreign/type-mismatched handles and stale
  expected revisions refuse; unrelated registration handles remain
  valid after a successful publication.
- SourceDriverDependency reports bounded nonsecret schema groups and
  exact counts for retained Sandbox bindings, live and retired retained
  checkpoint anchors, managed materialization recovery schemas and
  unresolved construction descriptors/input pins. Reuse original
  binding/anchor/receipt/release decoders, including absent or
  incompatible registered definitions. Closed managed rows still pin
  their actual original recovery schema. Historical terminal receipts
  without retained materialization are not an independent dependency.
  No source locator, recovery payload or permission inferred from a
  schema support range. Malformed or over-bound dependencies fail closed.
- Store remove_source_driver/replace_source_driver use the exclusive
  persistent Store owner (no clones/live barriers), current process
  and ordinary maintenance validation, one immediate SQL fence across
  dependency inspection and staged publication. External registry
  clones cannot bypass the Store. Any retained dependency blocks both
  removal and replacement in this conservative first cut; a declared
  version range alone cannot establish semantic takeover. Unattributed
  active/hazard source-mutation scopes block maintenance globally, even
  if their binding rows are absent. No automatic recovery or mutation
  of source state, grant, receipt, provider data or Store schema.
- VaultProviderDependency reports current attached grant counts by
  projection and whether the installed descriptor advertises it;
  this is a trusted host diagnostic, not an Agent View or actual
  provider authorization. Quiescent registry withdrawal keeps all
  durable grants and encrypted SecretStore custody untouched. An
  unavailable registration denies typed lookup/use; same stable key
  reinstallation does not itself revive original authority. The
  configured signing provider still needs exact current authority/key
  and explicit grant reattachment where its generation changes.
  Existing independent live provider/grant revocation remains the
  running-Process withdrawal mechanism; registry maintenance never
  forcibly drops a live broker or implementation.
- Grouped regression: original typed source registry rejects live
  owners/readers/Arc/Weak, stale and foreign handles; successful
  dependency-free replacement/removal/reinstall advances only the
  intended registration/revision. Reader does not keep a dropped
  publisher alive. Exclusive Store fixture rejects clone bypass,
  live implementation and unattributed Unknown mutation custody;
  exact original recovery permits subsequent maintenance. Actual
  checkpoint capture/restart fixture enumerates unresolved recovery
  and binding pins even with absent driver. Retained anchor fixture
  counts retired roots, refuses replacement with actual remaining
  durable dependencies, and checks successful cleanup changes counts.
  Actual Git managed release fixture verifies closed-layout recovery
  schema counts before and after physical retirement. Configured
  signing fixture rejects live readers/Arc/Weak, withdraws definition
  without key or grant mutation, reports unavailable projection and
  requires explicit authority reattachment after reinstall. Initial
  regression compile error used a nonexistent public recovery API;
  corrected to the existing private receipt-owner transaction.

Validation: L5 locked/offline core library 102 passed / 1 existing
ignored; Store exclusive maintenance 1/1, checkpoint owner 4/4,
Vault signing 2/2 (final rerun 1.17s); Host actual Git lifecycle 1/1
(160.78s) and source Process 2/2 (6.48s); Actor lifecycle 3/3
(57.36s); actual native executable 1/1 (35.74s). 116 distinct tests
passed, no outstanding failing selected test. Strict all-feature/
all-target core/Store/Host/CLI Clippy (after boolean test assertion
cleanup), all-feature build and durable/minimal all-target checks
(existing feature-specific warnings), scoped fmt/diff passed.
The earlier test-only compile issue and lint were corrected and
relevant tests rerun. Prior five historical Store failures, full
workspace, pinned Nix and other platforms not rerun.

Scope: trusted quiescent local host maintenance only; not dynamic
ExtensionRegistry generation replacement or live reload. Source
dependency-bearing replacement remains refused until explicit
semantic compatibility validation is qualified; old missing-schema
startup remains fail-closed. Vault withdrawal is not a key purge,
grant revocation, proof erasure or generic provider migration.
No registry mutation RPC, automatic cleanup, shared participant
execution, new containment backend or frozen release changes.

Next: actual production-reviewed Process containment and dispatch
with original driver, source and Vault authority; select a coherent
bound-Agent structural mutation or remaining original host gate
if that owner is occupied. Continue explicit compatibility validation
for dependency-bearing replacement only with real provider semantics,
not a schema-range shortcut. Keep task-bearing/cross-Project restore,
partial/scratch layout and shared/participant source execution, wider
protected Views/manifest-preserving exports, dynamic Extensions and
final Phase 3 acceptance open. No push or repin.

## Previous local implementation delta — 2026-11-27: explicit physical retention reconciliation RPC

Parent `435bd7d44430168c96f1216bdb79ede36e052569`; published AW main
`0f9807f4` at preceding push, dotlink main `85ceccc1`, frozen
`576d0a1a`. L5 only, scoped clean at entry. Store v60, product 0.15.0,
Git recovery v4 and frozen release unchanged.

- Separate explicit local Actor-owner maintenance capabilities:
  `--agent-checkpoint-retention-approval` and
  `--agent-sandbox-retention-approval`, selecting the existing private
  version-1 exact Git administrative approvals. Serialized host methods
  `checkpoint_retention_reconcile(id)` and
  `sandbox_retention_reconcile(ref, rev)` use the original authenticated
  connection and request-ID gate, independently advertised. No implicit
  cleanup on checkpoint_delete or sandbox_close; no path, provider,
  recovery or authority supplied by the RPC client. Native-source
  execution mode excludes both new flags. Host verifies the bound
  Actor, current writer and original Agent before dispatch; exact current
  Project and configured resource/revision must match.
- Reuse existing checkpoint/Sandbox retention owners and private
  approval lease, exact original immutable anchor/Applied worktree
  provenance, driver pinning, complete source mutation barrier and
  physical proof through original settlement. The existing resource-
  scoped cleanup identity (checkpoint ID or original closed Sandbox
  revision) is the durable reconciliation identity, not a new generic
  request ledger. Retired/closed resources are required; no lifecycle
  promotion, new construction, arbitrary Git ref deletion, user edit
  disposal or object GC. Checkpoint success returns only settled status;
  Sandbox returns bounded redacted snapshot. Reconciliation of Unknown
  custody retains the exact original set and can prove already-absent
  retention, never treat a changed ref as permission to remove it.
  Current configured approval still required on the maintenance surface;
  terminal owner replay does not probe Git or rematerialize.
- Checkpoint cleanup now observes the current local Workspace writer
  before acquiring independent physical approval and compares the
  writer observation and exact retained set again in the actual claim
  transaction. Read-only or changed writer refuses before any effect
  claim. Factual settlement retains its existing independent source
  lease and dependency checks; later policy changes cannot erase
  completed physical facts.
- Whole-layout dependency gate distinguishes open aliases and retained
  children (existing rules), closed aliases with original managed
  construction/attachment provenance (still physical custody), and
  passive closed aliases with no managed descriptor (not an independent
  physical release owner). Conflicting managed aliases refuse before
  external approval. Reuse exact existing provenance readers, not a
  new dependency table or inferred path owner. Common ordinary-checkout
  fence now checks canonical protected layout overlap and exact
  directory identity as well as lexical overlap. RPC maintenance
  excludes the current controller's root/cwd from backing and cleanup
  destinations; independent host must still exclude all external
  writers/mount aliases/non-cooperating users. No stronger containment
  or linked-layout promotion.
- Actual Store retirement regression: live shared anchors, partial
  release and missing driver restart retained; read-only writer and
  writer epoch/revision change during authorization refuse with no
  cleanup hazard or changed anchors. Existing restore regression
  preserves closed passive alias semantics. Actual Host Git fixture
  uses two independent closed managed layouts and deliberately injects
  ambiguous exact materialization metadata in the isolated Store;
  both owners refuse before physical approval, exact fixture field
  restored with both worktrees intact. Actual CLI Git lifecycle
  qualifies both configured RPC maintenance paths, open/live and wrong
  target/Project/revision refusals, controller layout and symlink alias
  exclusions, original changed-ref/dirty-worktree hazards, reopen
  recovery and idempotent release with other retention and history
  preserved. Protocol tests verify separate enabled flags, duplicate
  envelopes, arbitrary path and disabled capability refusal.

Validation: 13 distinct selected tests passed: headless protocol (8), Store
checkpoint retention and restore (2), Host Git restore/publication/recovery
(1, 169.43s), CLI offline Git checkpoint lifecycle (1, final rerun
93.89s), native-source executable RPC (1, final rerun 46.65s).
Locked/offline strict all-feature/all-target Store/Host/CLI Clippy,
durable/minimal checks, executable help and required-owner/native-source
flag conflict checks, scoped rustfmt/diff passed. Initial fixture guard
and retained Store clone errors were corrected; separate RetentionApprovals
Clap group fixed the executable's duplicate flattened group error.
Only isolated fixture retention was released. Prior five historical
Store failures, full workspace, pinned Nix, and non-Linux gates not rerun.

Scope: existing exact ordinary Git retained checkpoint refs and
original managed named worktrees, independent operator-approved
maintenance only. No generic live source retention, automatic GC,
linked backing maintenance, raw/unmarked materialization disposal,
broader provider administrative capabilities, or full-workspace
qualification. The typed controller capability is a separately
trusted host decision, not authority derived from the client's
Agent ACL. RPC port qualification uses actual Git owner fixture and
headless dispatch tests; full end-to-end subprocess exercising both
new physical maintenance methods not yet qualified.

Next: registry compatibility and durable/live dependency enumeration
for safe source/Vault provider retirement and replacement, then
remaining bound-Agent structural/participant paths and reviewed
production Process/extension containment/dispatch. Keep source-bearing
task/cross-Project restore, protected broader sharing/manifest transport
and unsupported physical layouts explicitly pending. No push.

## Previous local implementation delta — 2026-11-27: explicit source construction RPC dispatch

Parent `92aefcbe47f71535ceaf14480665560447759116`; published AW main
`0f9807f4` at preceding push, dotlink main `85ceccc1`, frozen
`576d0a1a`. L5 only, scoped clean at entry. Store v60, product 0.15.0,
Git recovery v4 and frozen release unchanged.

- Source construction RPC uses a new small host composition module,
  `src/source_construction_rpc.rs`. Explicit local Actor-owner stdio
  configuration only: `--agent-sandbox-create-approval` (exact retained
  Project baseline), `--agent-sandbox-derive-approval` (exact parent and
  revision), `--agent-checkpoint-capture-root` (private git-native.json
  directory and complete required Git capture authority),
  `--agent-checkpoint-restore-approval` (exact checkpoint/destination).
  Paths selected exclusively by trusted host, never request params.
  Native-source execution mode excludes these constructor flags; captured
  restore conflicts with existing empty-baseline restore-root flag.
- `sandbox_create(project?, from?)` uses serialized existing request-ID
  gate, current Actor/Project and exact parent selector. Select baseline
  vs derive only via explicit configured approval, no fallback. Reuses
  original `sandbox_create::create` / `sandbox_derive::derive` and the
  actual Store/SourceDriver preparation receipts, physical fences and
  redacted snapshot. Both variants use the same semantic constructor
  namespace; switching parent/baseline on same request cannot create
  another Sandbox.
- Checkpoint create can select the original captured-source Git port
  (`sources=auto` or bounded named array); canonicalize Agent ref in
  exact current Project. A changed contextual Agent on reconnect cannot
  retarget the same request. Explicit `none` delegates to existing
  history-only port only if independently enabled; without capture root,
  original history/empty-Auto capability unchanged. Configured capture
  path requires nonempty required sources for Auto, never silently
  falls back to history-only after a failed capture. Complete configured
  Git approval requirements remain; selected names cannot broaden it.
- Captured-source restore uses existing request parser and exact
  `checkpoint_restore::restore` owner. Default same Project, private
  access, taskless only; explicit project/task/other access refused.
  Checkpoint metadata determines same-Project scope before fresh work,
  exact result scope checked on replay; no activation or task enqueue.
  Existing empty restore port remains separate. Responses reuse bounded
  metadata and never return raw materialization/anchor/approval details.
- Replay follows original durable owner before current approval/path
  inspection, not a new request cache. Unknown or Prepared refuses
  ordinary retry. Existing offline `sandbox-create`, `sandbox-derive`,
  `checkpoint-capture`, `checkpoint-restore` accept
  `--agent-rpc-request` only with `--agent-recover` or
  `--agent-abandon`, retaining the raw original stdio envelope ID
  and exact original semantic selectors. Shared operation namespace
  helper preserves ordinary CLI prefixes and same RPC IDs:
  rpc:stdio:sandbox-create, rpc:stdio:checkpoint,
  rpc:stdio:checkpoint-restore. Recovery does not require the original
  RPC connection; exact independently approved inspector still
  required for unresolved physical effects. No generic recovery RPC
  or new destructive permission.
- Extend existing actual Git lifecycle fixture: new baseline, derivation,
  dirty capture and exact captured restore through the actual RPC ports;
  original index/tree/HEAD, no activated Agent, redacted metadata,
  exact replay with missing approval, conflicting semantic request,
  wrong mode/Project/access/task refusal. Existing prepared interruption
  and abandonment regression retained; actual interrupted restore and
  derive use RPC IDs and explicit offline selector; ordinary RPC retry
  refuses before rematerialization. Full transport test verifies
  advertisement, one serialized Sandbox construction, duplicate
  request and arbitrary path rejection. Existing concurrent metadata
  read order retained. Initial lint needless borrows and fixture
  dispatch order corrected; no runtime policy weakening.

Validation: L5 locked/offline headless protocol 8/8, original native
executable 1/1 (37.68s), recovery namespace 1/1 and final actual Git
checkpoint lifecycle 1/1 (84.58s; includes all four constructor ports
and interrupted RPC restore/derive recovery). Strict affected all-target
Clippy, durable/minimal all-target checks, scoped rustfmt/diff passed.
Actual CLI help verified all four public --agent-* flags and recovery
selector; missing Actor owner and conflicting restore-mode parse rejected.
11 distinct selected tests passed. Prior full Store 272/277 (five known
legacy failures) not rerun; no full-workspace or other platform claim.

Scope: existing retained-version fresh/complete required Git parent
derivation, exact configured captured-source capture and taskless
private same-Project restore only. No generic source-free Auto on the
configured capture port, broader source policy, task-bearing restore,
cross-Project restore, mutable baseline auto-selection, arbitrary
external retention cleanup or source-aware execution promotion.
Physical retention and bound-Agent structural mutation remain
independent authority gates. New constructors are qualified via real
port fixture plus transport dispatcher tests, not a full actual stdio
subprocess invocation of all four. No new Store schema or owner.

Next: physical retention authority and explicit host dispatch for exact
retired checkpoint / closed Sandbox cleanup (not automatic GC), then
remaining Phase 3 provider/extension and containment, bound-Agent
structural mutations, protected wider Views and disclosure contracts.
Retain held task-bearing/cross-Project restore and legacy participant
paths until qualified. No push.

## Previous local implementation delta — 2026-11-27: live provider-owned signing broker in original Process

Parent `5941d9f9cdc5dc9ad7fff51ab7d88d3212cd4d9a`; published AW main
`0f9807f4` at preceding push, dotlink main `85ceccc1`, frozen
`576d0a1a`. L5 only, scoped clean at entry. Store v60, product 0.15.0,
Git recovery v4 and frozen release unchanged.

- Linux connected anonymous request/reply socket uses the same private
  inherited descriptor helper as the existing one-shot read capabilities.
  Both parent-side descriptors retain CLOEXEC; only the exact child peer
  inherits its descriptor. Host endpoint nonblocking, no named path,
  listener, external helper, service or second Process lifetime.
- `SpawnOnce::spawn_with_request_socket` moves the socket/handler into
  the actual Spawned/Process owner only on successful original spawn.
  Finite Process wait services the optional channel in its existing
  cancellation/deadline/leader-ready select. No detached broker task.
  Child EOF, malformed/refused request, reply failure or bounded request
  exhaustion closes the channel. Cancel/deadline/leader readiness retires
  it before stop/reap/drain and source proof. Original Linux spawn-lane
  cancellation probe moves into the channel; check before request and
  again immediately before actual reply. No borrowed non-Sync probe
  across suspension. One byte per request, max 64, max reply 4096 bytes;
  arm write readiness outside guard, one nonblocking guarded response,
  no partial continuation or delayed proof queue. Yield between requests.
  Interactive wait never retains an unserviced channel. Existing ordinary
  spawn, streams, statuses and reaping remain owned by aw-process.
  Tokio net feature enabled only for Linux in aw-process; lock unchanged.
- Original `SandboxEffectLaunch` authorizes a crate-private non-cloneable
  `SandboxEffectUse` only through the exact Broker launch path. It
  exposes no spawn or settlement operation. Reuse the same original
  intent/claim/complete lease pin, Store scope/writer, source binding,
  provider, current grant rev and ToolBinding/Actor fence for each use.
  Broker selected before the original claim via existing nonsecret
  VaultProcessProjectionClaim (Linux). Existing Env/File/Socket one-shot
  projection and direct host SigningBroker stay distinct.
- `SigningProcessBroker` belongs to the original registered provider
  and retains its selected exact policy, typed registry handle, fixed
  host-selected challenge and original effect use fence. On every byte
  'S' request re-acquire actual provider entry/key version and current
  original grant; derive a domain-separated effect-bound HMAC, then
  hold all authority through the actual bounded synchronous response.
  No raw key, cached proof, child-selected entry/scope/challenge,
  arbitrary message oracle, grant mutation or new ToolRecord. Reuse
  shared Process-proof encoding helper, preserve previous proof domains.
  `AW_VAULT_SIGNING_BROKER_FD` names the inherited descriptor; reply
  64 lowercase hex bytes + LF. Reserve all four provider integration
  names; collision refuses without fallback.
- Registered Process and serial foreground Graph route explicitly
  selects Broker on Linux through `SigningProcessProjection::for_projection`.
  Driver must independently opt in to reviewed Broker consumption.
  Adapter's existing fenced spawn seam can transfer the actual pins
  by value; legacy borrowed wrappers remain. Retain original launch
  pins and independent source authority (ordered custody) until broker
  retirement, then existing worker/driver physical proof and original
  direct/Graph settlement. No ordinary-route new custody allocation;
  optional broker uses one boxed channel/handler and shared custody.
- Real Host fixture: actual fixed builtin-only child receives two
  valid identical effect-bound replies, then independent provider
  withdrawal or removal of current Store grant causes the third request
  to receive EOF. Original pins/authority remain held during live use
  and retire before factual settlement. Existing independent authorized
  Vault metadata View is exercised while active and after revoke:
  unapproved entry/scope/challenge redacted; detached row absent.
  No new public metadata/status or credential surface.
- Real Actor fixture adds direct Broker call then native read/Broker
  node/read/conditional skip Graph in one original Turn; two replies
  per Process, only approved constant results, normal original custody
  release/revision/Run recovery and later queued Input. Earlier Env,
  one-shot file/socket, native/Process/Graph and protected history
  cases retained. Shared Process fixture checks repeated responses,
  invalid-request EOF, cancellation before actual spawn, cancellation
  during callback before response, and handler custody retired before
  the original receipt.

Validation: locked/offline L5 strict affected all-target Clippy passed.
All 300 selected tests passed: Process 10, Unix platform 14, Host source
Process 2, Store Vault 2 / Sandbox owner 4 / history owner 5, adapter 259,
Actor lifecycle 3 (56.62s), native executable 1 (34.19s). Durable and
minimal all-target checks passed (existing dead-code warnings), executable
reports aw 0.15.0. Scoped rustfmt and diff checks passed. Prior full Store
272/277 result (five previously documented legacy failures) was not rerun;
no full-workspace, pinned Nix or non-Linux qualification is claimed.

Scope: fixed host-selected, derived signing proof broker on Linux
reviewed finite registered Process and Graph consumers. Broker is an
explicit grant kind, not a reinterpretation of one-shot Socket grant.
Provider withdrawal/Store removal serialize against guarded response
publication: no newly authorized reply after withdrawal, no retroactive
erasure of already delivered or queued kernel bytes. The synchronous
provider operation must be bounded; no network wait in the guard.
No arbitrary message signing, interactive broker, raw credential
projection, public service/listener, general OS isolation, cross-platform
qualification or broader source/provider sharing. Driver must still
exclude unauthorized capability handoff and independently prove
permanent physical source quiescence. Existing actor-private disclosure
ceiling and metadata owner remain; broader metadata/data Views and
manifest-preserving legacy transfers remain held.

Next: close remaining Phase 3 production Sandbox/Vault host RPC
construction/capture/restore dispatch and physical retention authority;
qualify broader provider/extension dispatch only under reviewed
containment and independent disclosure contracts. Keep remaining
legacy participant/shared/forked layouts, raw credentials and broader
manifest transport explicitly pending. No push or pin promotion.

## Previous local implementation delta — 2026-11-27: protected source/Vault disclosure custody and inherited history

Parent `7be6b9ef59d3fe07f9c6b6f427570699ae57610f`; published AW main
`0f9807f4` at preceding push, dotlink main `85ceccc1`, frozen
`576d0a1a`. L5 only; scoped clean at entry. Store v60, product 0.15.0,
Git recovery v4 and frozen release unchanged.

- `history_owner/source.rs` uses the existing immutable content-addressed
  disclosure DAG and `source_actor_v1` authority root, keyed by the
  original Session with one stable-user maximum audience. No independent
  source/provider share policy has been qualified, so the ceiling is
  deliberately whole-Session and actor-private. Require the sole active
  stable user across the legacy Session audience, Agent branches/ACLs
  and shared draft readers before source-aware activation and again in
  the actual source custody claim transaction. Agent Share, Project
  rights or an earlier history grant cannot widen this ceiling.
- Original direct/Graph claims retain the exact original effect/run
  provenance, complete source binding commitment and immutable manifest
  in the same transaction as the original lease/claim. Separate source
  and optional Vault fact edges share the common authorization root.
  Claims describe potential exposure, including unresolved and factual
  no-start cases, not evidence of success. Existing claims without the
  new fields remain decodable; no retroactive provenance is fabricated.
  History seal and Event publication collect exact claim manifests along
  original Run ancestry, including the active prompt. History forks and
  accepted EventInput dependencies carry the existing DAG references;
  multi-root walks deduplicate shared nodes within existing bounds.
- Existing Session, Agent, participant and draft authorization owners
  enforce the ceiling, including before the earlier-audience replay
  shortcut and at ACL mutation. Whole recipient Session/Agent audience
  is checked for Event delivery. Tree/branch views read authorization
  and content under a common SQLite snapshot. Legacy context-artifact
  transfers, JSONL archive and Workspace replica export cannot yet
  preserve this manifest: protected data refuses those paths rather
  than silently declassifying. Same-user exact history fork remains
  available. No parallel ACL service or schema migration.
- `VaultProcessProjectionClaim` commits to the exact nonsecret provider
  entry, name, scope, grant revision and projection kind before Process
  admission. No challenge, proof, key bytes or descriptor paths enter
  that commitment. Fenced launch must consume that same selection and
  revalidate the existing live provider/grant; an ordinary launch or a
  different otherwise-authorized selection refuses. The registered
  signing Job route and existing finite/interactive signing APIs seal
  the claim. Unfenced admission cannot consume it. Actual Process
  owner, proof transports, terminal/release/reconciliation contracts
  and physical quiescence requirements remain unchanged.
- Actual Actor fixture refuses pre-existing extra Session viewer at
  source activation, permits original private source execution after
  viewer retirement, denies late regrant/export, and retains the exact
  original Turn and protected ceiling in a same-user history fork with
  no source layout. History-manifest owner fixture checks prior history
  grant refusal, unchanged revision, Event reader allow/deny and refusal
  of a recipient with an extra legacy viewer. Host Process fixture
  checks different valid Vault selection and ordinary-launch downgrade
  both factual no-start, then verifies original successful claim contains
  one source fact, one Vault fact and one common authority root. Prior
  native/Process/Graph/Vault recovery and original queued Input cases
  remain exercised.

Validation: L5 locked/offline history owner 5/5 (2.03s), Actor lifecycle
3/3 (53.04s), Host source Process 2/2 (6.27s), native executable
1/1 (35.24s); strict Store/Host/CLI all-feature/all-target Clippy
with -D warnings, durable/minimal all-target checks, scoped rustfmt
and diff check passed. Existing profile-specific dead-code warnings
remain. Full Store all-feature library 272/277 (322.60s), including
the five focused history tests; exactly the five earlier recorded
legacy failures reproduced:

- agent_host::tests::host_agent_state_shell_creates_reads_edits_and_fences_future_admission:
  closed legacy Job Event subscription after DL-200 cutover.
- principal_groups::tests::v38_to_v39_backfills_domain_user_principals_without_changing_handles:
  foreign key constraint during legacy downgrade.
- remote_start::tests::v35_open_migrates_legacy_remote_start_and_agent_exposure_indexes:
  preexisting agent_state_current table.
- remote_view::tests::remote_view_grant_is_reconnectable_only_for_exact_read_identity:
  schema 60 vs obsolete expectation 35.
- remote_view::tests::remote_view_v34_to_v35_migration_preserves_store_identity:
  preexisting policy_admission_current table.

278 distinct selected tests passed; no new failing Store test relative
to the documented prior broad runs. No full-suite-green claim or
unrelated fixture repair. Parent broad suite not independently rerun.

Scope: reviewed derived Env/File/Socket proof consumers and actual new
source-effect claims, conservative stable-actor-only disclosure. No raw
Vault credential projection, generic byte taint, retroactive protection
claim for old unmarked custody, independent external source/provider
share policy, arbitrary participant/extension execution or full data
surface qualification. Exact manifest-preserving legacy transfer and
export, general protected provider metadata/Views and live revocable
broker/socket remain to be implemented. No new listener or containment
backend; one-shot socket remains bounded delivery. Next cut: qualify
provider-owned live broker/socket with exact revocation and metadata
ceiling, then remaining disclosure transport/production dispatch,
reviewed physical containment and Sandbox/Vault host RPC/retention.

## Previous local implementation delta — 2026-11-27: anonymous Vault file/socket proof capabilities

Parent `34ebeb284e7587fd3f190e80b9d388504e135ea7`; published AW main
`0f9807f4` at preceding push, dotlink main `85ceccc1`, frozen
`576d0a1a`. L5 only, scoped clean at entry. Store v60, product 0.15.0,
Git recovery v4 and frozen release unchanged.

- Linux platform primitive `install_child_read_capability` owns an
  anonymous kernel read capability in the original one-shot Command.
  File uses non-executable sealed memfd (write/grow/shrink/seal seals,
  MFD_NOEXEC_SEAL; unsupported kernel fails closed), rewound to start,
  exposed through the child's /proc/self/fd/N. Socket uses connected
  UnixStream pair, bounded nonblocking producer, read-only consumer,
  queued payload then EOF; no listener or surviving producer. Neither
  creates a named file, socket path, helper Process or second lifetime.
  Kernel-allocated nonstdio descriptor remains close-on-exec in parent;
  owned pre_exec callback clears CLOEXEC only in the exact child.
  Command drop retires parent descriptor on success, refusal, error or
  cancellation. Child ownership remains with actual Process/descendants;
  trusted driver must exclude unauthorized readers/handoffs and prove
  permanent quiescence. No general OS containment promotion.
- Shared Process SpawnOnce adds reserved file/socket insertion and
  reusable environment collision precheck. Original final cancellation/
  deadline/spawn/attachment gate remains sole launcher. Linux only;
  other targets refuse, never fall back to temp paths or ambient env.
  No ordinary path overhead or new dependency. Existing Process
  capture, stop/reap, receipt, Job output and source custody unchanged.
- Existing SigningVaultProvider explicitly advertises File and Socket
  on Linux, alongside existing Broker and Env. Derived proof transport
  selected by `SigningProcessProjection::for_projection`; legacy
  `new` remains Env, old proof encoding unchanged. New kinds have
  separately domain-separated HMAC and sealed runtime identity. Exact
  provider entry, grant revision and actual selected kind rechecked
  inside original Sandbox/Actor/Tool/Store/provider final launch fence.
  No raw key material. Reviewed driver opt-in
  `prepare_with_signing_capability` defaults to original Env behavior,
  refuses File/Socket unless explicitly implemented. The fixed provider
  names are AW_VAULT_SIGNING_PROOF (hex), AW_VAULT_SIGNING_PROOF_FILE
  (child-local sealed file path), AW_VAULT_SIGNING_PROOF_SOCKET_FD
  (connected one-shot input descriptor). File/socket carry 64 hex
  bytes plus newline. All three reserved names checked for collision,
  including non-selected kinds, before materializing the capability.
  Existing direct finite/interactive Env API remains compatible.
- Actual original Process runtime test consumes each anonymous
  capability; verifies parent CLOEXEC and exact parent object retired,
  sealed file read and write/execute refusal, socket payload then EOF;
  late cancellation or unused launch token after materialization
  must retire the original parent object without spawning. Real
  grouped Actor fixture adds four Linux cases: file requested with
  Socket grant refuses; valid direct and Graph sealed-file consumers;
  Socket with reserved Env collision refuses; valid direct and
  Graph connected-socket consumers. Fixed reviewed Bash commands
  emit only approved nonsecret constants, no raw proof/key output
  or persisted named projection. Exact claimed no-start and writable
  revision counts, whole Run recovery, unchanged original history,
  source index and later queued Input. Earlier Env, native and Process
  cases retained.

Validation (L5 locked/offline): real Actor lifecycle 3/3 (52.80s;
nineteen deliberate caught Actor losses), shared Process 9/9, Unix
platform 14/14, Host source Process 2/2 (6.26s), standalone Vault
signing 2/2, Sandbox owner 4/4 (2.07s), adapter library 259/259
(1.38s), native executable 1/1 (34.29s, ordinary and linked layouts).
Initial standalone Vault run found an obsolete universal Socket
unsupported assertion; now verifies Linux-only File/Socket advertisement,
while the actual cross-kind grant refusal is independently tested by
the Actor fixture. No runtime relaxation. Strict affected all-feature/
all-target Clippy, durable/minimal checks (existing profile dead-code
warnings), version and scoped fmt/diff passed. 294 distinct selected
tests passed. Full workspace, pinned Nix and other platforms not rerun.

Scope: qualified concrete derived signing proof, Linux anonymous
file and one-shot connected socket, fixed reviewed direct/foreground
Graph consumers. Socket is a bounded one-shot delivery capability,
not an interactive signing broker/service or arbitrary socket path.
File requires kernel non-executable sealing and visible trusted procfs.
Parent fd closure is factual, not proof of erasure from a child or
arbitrary descendant; independent physical containment and quiescence
still required. No raw secret projection, generic disclosure laundering,
mount convergence, general arbitrary shell or cross-platform support.
Provider rotation governs future materialization, not already-delivered
proof bytes. No retroactive revoke claim.

Next: protected raw Vault/Source disclosure propagation through original
Job/Tool/Run owner and authorized Views; then provider-specific live
broker/socket revocation and production containment/dispatch as required.
Remaining host RPC, extension and retention gates remain. Phase 3 underway.

## Previous local implementation delta — 2026-11-26: provider-selected signing proof in original Process/Graph runtime

Parent `0f9807f41456f9a29817de4a18fbf304da6417a5`, independently
verified published AW main at preceding push. Dotlink main `85ceccc1`, frozen
release `576d0a1a`; all clean at the preceding push. L5 only.
Store v60, product 0.15.0 and Git recovery v4 unchanged.

- Connect the existing concrete local SigningVaultProvider (dedicated
  encrypted LocalSecretStore) derived Env proof to the registered
  foreground Process driver/Job owner. New explicit host-only
  `SigningProcessProjection::new` selects a typed live provider handle
  and fixed named entry/scope/grant revision/challenge; validate bounds
  and exact registry/Env kind. Selection does not confer authority.
  `SourceProcessHost::with_signing_projection` and
  `GitNativeSourceHost::build_execution_with_signing_process`
  (`SigningSourceProcess` typed driver + projection) compose the
  existing root-free original Agent and source-aware runtime. Batch
  must be explicitly selected for Graph nodes; the same fixed route
  also handles direct Process calls. Ordinary routes retain behavior.
- Require driver opt-in via `prepare_with_signing_proof` (default
  refusal). The registered driver must enforce its independent
  physical policy and reviewed proof-consumer/result-disclosure
  contract. Driver preparation receives only host-selected metadata/
  challenge, never a derived proof or key. The selected provider
  identity/revision/entry/scope/challenge/grant participate in the
  existing in-memory sealed runtime binding, not a new receipt or
  persisted secret. No model-provided entry/target/key/credential
  selection, no raw secret export, no ordinary fallback on denial.
- Reuse the original `signing_projection`, `run_fenced_source_process`,
  actual one-shot SpawnOnce, original Process receipt, Job streams,
  source lease and direct/Graph terminal callback. The concrete
  provider guard and existing current Sandbox/Actor/ToolBinding/
  Store writer/complete source claim + VaultGrant gate remain held
  across derived HMAC and synchronous OS spawn. Only the provider
  reserved AW_VAULT_SIGNING_PROOF value is inserted; collision or
  stale/missing provider decision refuses before spawn. The Store
  Vault projection seam now also requires actual Process peer
  authority (not native or host-origin arbitrary effect). Selection
  validation uses the existing exact opaque Vault identity rules.
  No change to the existing effect-bound HMAC encoding, key custody,
  source effect identity, recovery facts or durable schema.
- Real Actor/Store/Job grouped regression adds three signed-projection
  cuts: provider rotation after route installation/activation with
  stale original grant, prepared reserved environment collision,
  then valid proof-bearing direct Process and mixed native/Process
  Graph in the same original Turn. The reviewed fixed Bash builtins
  require a 64-character lowercase hex proof and emit/write only
  approved nonsecret outputs. Each case uses actual separate
  encrypted provider custody and explicit Agent attach. Wrong
  provider registry refused. Denied projections never start and
  have exact claimed no-start releases without writable revision
  advance. Valid direct+Graph writes advance revision twice; actual
  output metadata, original history, Git index, source/queue recovery
  and later pending Input preserved. Original native, Process and
  Graph physical recovery cases retained. Existing lower finite/
  interactive signing tests remain unchanged. No new grant migration.

Validation (L5, locked/offline final source): Actor lifecycle 3/3
(40.88s; fifteen deliberate caught Actor losses in grouped fixture),
Host source Process 2/2 (6.26s), standalone Vault signing 2/2 (1.24s),
Sandbox owner 4/4 (2.15s), adapter library 259/259 (1.38s), native
executable 1/1 (34.02s, ordinary and linked layouts). Strict affected
all-feature/all-target Clippy, durable/minimal checks (existing profile
dead-code warnings), actual version/help and scoped fmt/diff passed.
271 distinct selected tests passed. Full workspace, pinned Nix and
other native platforms not repeated.

Scope: real local provider-specific derived Env proof on explicitly
reviewed registered Process and serial foreground Graph embedding
host. No arbitrary shell authorization, byte-level taint, raw secret
file/env or socket capability, provider-wide mount, generic credential
export or public default Graph activation. The proof is materialized
in the reviewed child environment; no retroactive erasure/instant
revocation or relying-service freshness claim. Fixed fixture asserts
safe proof consumption, not arbitrary output declassification.
Underlying general Unix descendant containment remains fail-closed.
No publication, pin change or frozen release mutation.

Next: qualify actual file/socket capability projection using a concrete
provider and protected reserved integration point, with exact lifetime/
retirement under the existing Process owner (no caller-supplied path,
raw secret without disclosure ceiling, independent second lifecycle,
or new mount convergence shortcut). Complete protected disclosure and
provider-specific production dispatch, then remaining physical
containment/extension, host RPC and retention gates. Phase 3 underway.

## Previous local implementation delta — 2026-11-26: registered foreground Process Graph nodes

Parent `148b127c1d18ac73805415d316c81882192b6c5d`; last verified
published AW main `3eb2da22`, dotlink main `85ceccc1`, frozen release
`576d0a1a`. L5 only, scoped clean at entry. Store v60, product 0.15.0
and Git recovery v4 unchanged.

- Add exact `ProcessGraphSourceV1` trusted-host constructor route,
  distinct from original native-only `NativeGraphSourceV1` so saved
  native-only intents can never be reinterpreted as Process. Shared
  marker/peer predicates enforce exact native or Process binding.
  `GitNativeSourceHost::build_execution_with_process_graph` requires
  explicit batch selection, at least one eligible native peer and one
  registered foreground shell constructor. Reuse the same independent
  Git approval, typed driver, original Agent registry, source fence
  and root-free JobRuntime. The source Graph executor extends the
  original native operation route: one actual route object, not two
  unrelated executors. No ambient shell/filesystem fallback, nested,
  background, interactive, wake, dynamic router or additional controls.
  Native-only Graph and direct native+Process builders stay narrow.
- The existing JobHost seals constructor+peer authority in each Graph
  plan, keeps direct Process task authority distinct in the same
  runtime, and supplies the original RunningNode, exact constructor
  and peer snapshots to the registered source Process executor.
  `SourceProcessGraphNode` is a borrowed observation of the original
  owner. Original streams, deadline, PipeProcess spawn/reap/terminal
  facts and JobManager result retention stay authoritative. Source
  worker defers positive physical proof against its actual original
  node or direct intent. The original ShellNode terminal persist
  callback consumes that exact proof/release before local terminal
  projection; missing proof yields Unknown, not success. Keep full
  receipt metadata and existing ordinary local behavior.
- Use the existing atomic combined ToolBinding/Actor Envelope fence
  for both claim and the final one-shot physical launch. Source Process
  also watches the constructor grant as well as peer withdrawal.
  Store checks the immutable constructor, actual sealed Graph/task/
  coordinate/plan, exact source/driver, complete named binding set and
  original writer. Reuse the exact admitted intent at final spawn
  (not a second claim); native driver cannot own Process node and vice
  versa. All Process nodes of one Graph use the same original shell
  route and DriverKey. No schema/ledger addition. Keep serial Graph
  width and direct source tool ceiling.
- Generalize original Graph recovery view's tool to shared NodeTool
  (native or Process), still actual outer ToolRecords; never synthesize
  peer receipts. Original bounded Run scan accepts direct Process and
  marked mixed Graph in the same Run only with one shell operation;
  native-only marker rejects Process. Claim-gated no-start and exact
  per-node release remain required. `recover_source_process_graph_node`
  takes `SourceGraphNodeRecoveryTarget` (constructor+coordinate) and
  exact original driver/Sandbox/Process selector; existing recorded
  proof/release replays before registry lookup. Fresh inspection needs
  actual registered typed driver with matching operation and
  independent permanently quiescent scope; proof guard held through
  existing atomic source release, no new node terminal/history.
  Native physical inspector cannot consume a Process node. Whole
  Run hazard/Input/queue reconciliation remains separate.
- Extend real grouped Actor lifecycle fixture with three mixed Graph
  cuts: actual direct Bash then native read, real registered Process,
  native read and conditional skip in same original Turn (two
  writable revision advances, exact two stream counts and retained
  exit); strict closed-descendant refusal before spawn with exact
  claimed no-start; actual reaped reviewed builtin-only Process
  whose independent driver proof is deliberately withheld, restart
  and typed independent recovery with original checkout pins.
  Wrong native sibling/absent registry refused, positive release
  replay requires no implementation. Whole Run held until missing
  proof consumed, then only original Input/queue retired, unchanged
  immutable Turn/Git index, later pending Input dispatched once.
  Prior direct/native Graph/artifact fault cuts remain. First fixture
  attempt used native Workspace mode, correctly denied shell; select
  explicit Trusted fixture mode, no production permission change.

Validation (L5, locked/offline final source): Actor lifecycle 3/3
(33.52s; twelve deliberate caught Actor losses in the grouped fixture),
adapter library 259/259 (1.39s), binding authority 6/6, Host native/
Process 2/2 (6.29s), standalone Store Sandbox owner 4/4 (2.17s),
shared Job 89/89, Process projection 4/4, native executable 1/1
(34.47s, ordinary and linked layouts). Strict affected all-feature/
all-target Clippy, durable/minimal checks (existing profile-specific
dead-code warnings), actual version/help and scoped fmt/diff passed.
368 distinct selected tests passed. Full workspace, pinned Nix and
other native platforms not repeated.

Scope: fixed serial foreground Graph on qualified Git embedding-host
route. Actual reviewed builtin-only fixture proves receipt/custody
composition, not arbitrary shell or kernel descendant containment.
Strict Unix containment still refuses before spawn. The withheld-proof
test retains actual observed reap in fixture memory, independent
approval and fixed no-descendant semantics; not an arbitrary OS-crash
proof. Combined authority revalidation and watch implemented; no
separate arbitrary live-revocation/escape qualification. No public
Graph activation CLI, dynamic extension, shared/forked/participant
scope, pin change or frozen release modification.

Next: provider-specific Vault projection through these original
source-aware Process/Graph owners (actual independently held file/
env/socket capability and protected disclosure), general reviewed
physical containment and extension dispatch, then remaining
production Sandbox/Vault host RPC and retention gates. Phase 3
remains underway.

## Previous local implementation delta — 2026-11-26: exact native Graph physical recovery and compact Job status

Parent `d10ab7b5033f25524aca30961ca464c3f5f3d16d`. Published AW main
`3eb2da22`; dotlink main `85ceccc1`; frozen release `576d0a1a`.
L5 only; clean at entry. Store v60 and product 0.15.0 unchanged.

- Fix the prior 64-node compact Job status overflow without widening
  the 8 KiB control/result minimum. The shared Process status detail
  reports affected streams as `truncated=stdout|stderr|stdout,stderr`
  and `incomplete=stdout|stderr|stdout,stderr` (omitted when neither).
  Retain original exit/signal, semantic stop and Graph status. The full
  typed terminal and direct ShellNode result retain the exact prior
  counts and boolean fields. Format into one String. Strengthen the
  original assertion with distinct maximum-length signed signals,
  longest semantic stop reason and both stream flags; verify every
  coordinate and its evidence still fit. Shared Job 89/89, runner 4/4
  passed, resolving the previous one failure.
- One original recovery transaction handles direct tool effects and
  exact native Graph coordinates. Existing recorded-only Graph recovery
  delegates to the same owner without an inspector. New
  `sandbox_recover_graph_node_exact` checks original immutable Graph,
  task/Job binding and sealed node/coordinate, driver, actor/site,
  requested effect and exact bound Sandbox before replay/inspection.
  `SandboxToolRecovery` carries the actual original outer records and
  optional `SandboxGraphNodeRecovery` (binding, native tool, arguments);
  no fabricated peer ToolRecord, new node transition or history. Fresh
  proof may settle a claimed node, not assert no-start. Existing release
  or positive proof replays without a physical inspector. Absent proof
  remains held unless the independently authorized inspector succeeds.
- Reclaim the existing whole original named-source barrier before
  inspection. Final release rechecks the original claim and closed
  outer logical boundary, complete original binding digest and current
  Sandbox; record positive quiescence with the actual recovery actor
  and original node release, advance writable revision, retire the
  exact barrier in one transaction. Failure/Unknown holds custody.
  Reuse the existing native worker's proof/commit and Job callback's
  release helper. Private recovery settlement alone can close a node
  with missing callback; the public live lease still refuses positive
  Graph settlement outside the original node callback. No change to
  direct release encodings, schema, Run
  owner or broader hazard/queue disposition.
- `GitNativeSourceResolver::recover_configured_graph_node` uses the same
  actual native/Git driver, independently approved checkout/backing
  pins and original artifact namespace as direct recovery. Keep proof
  guard and verified materializations through the original release.
  Existing `native-source-recover` accepts explicit private approval
  v3 with 1-based `node` coordinate (ordinary or linked); v1/v2 direct
  approvals remain exact, no node selector. No general Graph activation
  or native-turn-reconcile scope expansion.
- Existing grouped real Actor regression adds a fourth Graph cut. A
  deliberately unresolved Stage reservation in the real private
  artifact registry prevents positive quiescence on the actual node
  write. Lose Actor after the original interrupted outer receipt,
  reopen Store, keep later Input pending. Reject recorded-only
  recovery, wrong effect on released sibling, fresh false no-start,
  and wrong physical checkout identity; preserve artifact, revision
  and Run hazard on refusal. Real configured Git inspector cleans
  only registered Stage, leaves unowned lookalike, actual write and
  Git index intact, commits one positive source revision/release.
  Exact replay does not inspect; whole-Run reconciliation preserves
  original immutable Turn, releases original hazard/Input/queue only.
  Original native/Process/mixed/Graph proof-only cuts retained.

Validation (L5 locked/offline): shared Job 89/89 and runner 4/4;
Actor lifecycle 3/3 (24.65s final, nine deliberate caught Actor losses).
Adapter 259/259 (1.38s), Host native/Process 2/2 (6.19s final).
Standalone Store Sandbox owner 4/4 (2.05s final), actual native
executable 1/1 (35.42s final, ordinary and linked layouts, v3 selector
refuses direct tool). Strict affected all-feature/all-target Clippy,
durable/minimal all-target checks (existing feature-specific warnings),
actual CLI version/help and scoped fmt/diff passed. 362 distinct
selected tests passed. Full workspace/pinned Nix/other platforms
not repeated.

Scope: fixed serial foreground native Graph; physical inspection
requires original independent private layout/artifact authority and
permanent worker quiescence. Fixture fault at Stage boundary + Actor
loss, not actual OS crash inside arbitrary native mutation. Positive
Graph physical recovery qualified in the embedding host; CLI v3
selector is separately checked against direct recovery. Other physical
layouts/platforms, Process Graphs, arbitrary shell containment,
background/interactive and extensions remain unqualified.
No push, pin change or frozen 017 modification.

Next: qualify Process nodes in the original foreground Graph under
combined constructor/peer authority and the existing actual receipt/
independent quiescence proof. Keep per-node claims, exact recovery
selection and original Job transitions; no ambient shell fallback.
Then remaining Vault projection, production containment/host RPC
and retention gates. Phase 3 remains underway.

## Previous local implementation delta — 2026-11-26: exact foreground native Graph node source custody

Parent `b41d1507cdc8147254bf723936c1d8708f5d9ee5` (mixed direct native/Process
composition); published AW main `3eb2da2280dd1f2860e1303d64297e0710d7e93f`,
dotlink main `85ceccc1088e201c98c994a46a68834440eeab32`. L5 only; Store v60,
Git recovery v4 and product 0.15.0 unchanged.

- The original JobManager mints an exact immutable `RunningNode` from its
  sealed task, node plan and actual Running transition. `NodeExecutionBinding`
  records the original Job ID, run/graph/plan identity, coordinate and
  Running sequence; no new Job owner or scheduling ledger. Reuse the original
  task-run hash in recovery. Original native results, result retention and
  the JobManager terminal commit callback remain authoritative.
- `NativeGraphSourceV1` identifies the exact fixed local `batch` constructor.
  `configure_source_graph` and `GitNativeSourceHost::build_execution_with_graph`
  select explicit graph-eligible native peers and the same source route,
  complete Git approval and Agent registry; the root-free runtime has no
  ambient filesystem fallback. One foreground Graph, serial node ceiling,
  no Process, Remove, nested, background, interactive, wake or dynamic route.
  Both original constructor and peer binding/Actor grants are checked together
  under the existing publication and Actor locks at source admission; custom
  gates without combined authority support fail closed. Ordinary local Batch
  and existing fixed direct routes retain their own behavior.
- Extend original source-effect custody (not a new journal/table): an outer
  `ToolStarted` at sequence S owns the constructor, and each actual node at N
  uses `source-tool:S:N` with exact immutable node identity. Validate the
  original Graph/task, actual plan, peer binding, constructor and original
  writer/sandbox/driver; all sibling claims must belong to one Job. The full
  approved named source set is required, read-only for reads. The original
  native worker records positive physical quiescence and retains the source
  barrier. The JobManager's actual terminal persist callback consumes that
  proof with the exact node transition, advances the Sandbox revision when
  appropriate and releases the barrier in one Store transaction before the
  local terminal projection. Unknown or rejected settlement never promotes
  a successful effect or permits replay. Direct source-effect encoding and
  settlement remain backward compatible.
- Startup and `reconcile_source_turn` use the original bounded Run intent
  scan and atomic hazard/Input/queue disposition. Count each original
  Graph node separately, with positive releases or claim-gated no-start;
  skipped/unclaimed coordinates must have no contradictory custody. Reject
  unmarked/legacy or Process-containing Graphs, changed plans/Job identities,
  and incomplete/foreign evidence. The native-only API remains narrow.
  `sandbox_recover_recorded_graph_node` consumes only exact previously
  recorded quiescence after original outer logical closure (or replays an
  already released node); does not invent a missing node terminal or inspect
  physical artifacts. A claimed node lacking positive proof stays held.
- Real Actor/Store/Job regression adds three cuts to the previous grouped
  fixture: loss after outer intent before any node claim (four no-start);
  loss after actual read/write/read and conditional skip (three releases,
  one no-start); and refusal of the actual second node settlement callback
  after physical write/quiescence (foreign coordinate rejected, original
  proof retained, whole-Run recovery refuses until node proof is consumed).
  Reopen the Store, verify physical files and unchanged Git index, immutable
  original Turn, exact release/recovery replay, one writable revision advance,
  retire only original Input/queue, leave later pending Input for its actual
  dispatch. No synthesized execution facts. Earlier native/Process/mixed cuts
  remain in the same regression.

Validation (L5, locked/offline, final source): Actor lifecycle 3/3
(21.99s; eight deliberate caught Actor losses across the grouped fixture),
adapter library 259/259 (1.38s), binding authority 6/6, Host native/Process
2/2 (6.18s), standalone Store Sandbox owner 4/4 (2.11s), native executable
1/1 (35.37s, ordinary and linked layouts). Strict affected all-feature/all-target
Clippy passed after simplifying the binding comparison. Standalone Store
initially lacked the new shared Graph types; explicitly enable only the
required `aw-tools` batch/durable features. Standalone Store and CLI
durable/minimal all-target checks passed (existing profile-specific dead-code
warnings), actual CLI version/help and scoped fmt/diff passed.

One broader JobManager qualification failure: `aw-tools` filesystem::job
88 passed, 1 failed; `worst_case_compact_job_status_fits_control_plane_bound`
renders 8,458 bytes for 64 Process nodes against the existing 8,192-byte
control-plane bound. Neither its fixture nor rendering/runtime-admission
path changed in this slice; the parent was not separately executed. Keep
the assertion and existing limit intact; correct the projection/budget
contract before broader Job qualification. Total distinct test cases in
these runs: 363 passed, one failed. Full workspace, pinned Nix, and other
platforms not repeated.

Scope: qualified fixed foreground native Graph embedding-host route, with
serial nodes and exact recorded-proof recovery only. No independent physical
artifact recovery for a Graph node without positive quiescence yet; no
Process-containing Graph, arbitrary shell containment, background/interactive
or extension promotion. Faulted actual callback and Actor-task losses, not
OS process death inside arbitrary filesystem effects. No schema migration,
new public CLI Graph route or frozen 017 changes.

Next: resolve the compact Job status size-bound failure without dropping
required evidence or silently widening existing control budgets. Then
driver-specific independent physical recovery for the original Graph
node using the existing native artifact owners (without inventing a node
terminal), then Process nodes under the reviewed containment and combined
source/constructor/peer authority contracts; later Vault and remaining host
RPC/retention gates. Phase 3 remains underway.

## Previous local implementation delta — 2026-11-26: mixed direct native/Process source execution

Parent `3eb2da2280dd1f2860e1303d64297e0710d7e93f`, independently verified
published AW main. Dotlink main `85ceccc1` was also confirmed published;
tracking refs synchronized and both complete worktrees clean at entry.
L5 only. Store v60, Git recovery v4 and product 0.15.0 unchanged.

- Remove the artificial native-only versus Process-only split for the
  qualified direct source route. The adapter's original fixed native and
  foreground Process registration paths share one
  `configure_fixed_sources` helper. `configure_source_tools` explicitly
  selects both, with exact marked native routes and at most one fixed
  foreground Process constructor in the same original Agent registry.
  No ambient filesystem root, executable fallback, dynamic router,
  background/interactive/wake/Graph or control grant. The ordinary local
  tool configuration remains independent. Mixed source tools use a serial
  tool-policy ceiling (including reads) and the same root-free one-node Job
  runtime. The original complete source barrier, claim-before-effect gate
  and Process launch fence remain authoritative.
- `GitNativeSourceHost::build_execution_with_process` composes the
  original native route and registered typed Process driver from the
  same SandboxDriver registry and independent Git approval. The base
  identity and all approved Git materializations are verified in the
  shared live execution fence, reusing the native-only fence. Both
  routes use the original Agent binding, ToolBindingAuthority, post-
  ToolFinished settlement hooks, complete source authority and original
  claim/release owner. No extra source grant, registry or runtime.
  The Process driver still owns its actual containment and independent
  quiescence proof; shared Git identity approval is not OS isolation.
- `SandboxExecution` permits mixed direct selection only with exact
  `NativeSourceV1` and `ProcessSourceV1` trusted-local bindings and at
  most one shell operation. Native-only historical binding compatibility
  retained. Extend the existing bounded intent scan and original
  `reconcile_source_turn` transaction to both marked routes in one Run.
  Require original positive releases or exact unclaimed no-start per
  effect, complete original versioned source digest for claims, exact
  original native driver and Git layout when native intents participate.
  Reject mixed unmarked native intents, changed shell name, revised
  intent, generic Graph/Job and legacy Process. The native-only API/CLI
  still refuses Process Runs. No new schema, effect owner or recovery
  identity.
- Extend the existing real Actor/Store/Job lifecycle fixture with one
  mixed Run: native read, actual reviewed fixed Process, then lose the
  Actor at the original write ToolStarted ACK before claim. Verify both
  completed receipts and source releases, actual Process stdout/file,
  original Git index, absent final write, runtime retirement, exact
  restart without a source driver registry, released per-effect replay
  without inspection, 2 source releases + 1 unclaimed no-start, atomic
  hazard/Input/queue disposition and immutable original Turn. Later
  pending Input untouched until its normal dispatch. Mixed selection
  without live grant, with batch, or with another shell refused.
  Previous native/Process-only interruption and executable fixtures kept.

Validation (L5, locked/offline, final source): Actor lifecycle 3/3
(16.45s, five deliberate caught Actor losses), adapter library 259/259
(1.41s).
Host native/Process 2/2 (6.73s), Store Sandbox owner 4/4 (2.28s),
native executable 1/1 (34.45s, ordinary and linked layouts). Strict
affected all-feature/all-target Clippy, durable/minimal all-target
checks (existing feature-specific dead-code warnings), actual CLI
version/help and scoped fmt/diff passed. Full workspace, pinned Nix
and other native platforms not repeated.

Scope: qualified direct Git-backed native + one foreground Process
embedding-host composition. The test driver is a reviewed fixed-command
fixture; not arbitrary shell containment. General multi-node Graph,
background/interactive and extension execution need their own exact
original node/effect custody and independent physical authority.
No arbitrary shell CLI, strong Unix backend, shared/forked/participant
scope or frozen 017 promotion. No implicit driver replacement or schema
migration.

Next: extend the original Job/Graph and extension dispatch using exact
node-level source custody, rather than aliasing an outer ToolStarted
claim across multiple node effects; qualify the actual containment
driver and then remaining Vault projection/host RPC/retention gates.
Phase 3 remains underway.

## Previous local implementation delta — 2026-11-26: original Process Run/Input/queue reconciliation

Parent `8bcdb13b294b669b8a47e7c4f27c0e2758f3b5e6` (source-aware foreground
Process Job dispatch). Published AW main remains `7b92686`. L5, clean at
entry; Store v60, Git recovery v4 and product 0.15.0 unchanged.

- Generalize the existing bounded original Run intent scan and logical
  reconciliation transaction, not a second Process recovery owner.
  `SessionStore::reconcile_source_turn` returns `SourceTurnReconciliation`
  with the same fields as the original native result (compatibility alias
  `NativeTurnReconciliation`). The existing native-only API/CLI keeps its
  narrow original route and Git-layout restrictions. The source entry
  admits only the exact original local trusted-host native set or one
  fixed foreground Process constructor (`ProcessSourceV1`, exact bash/
  pwsh/powershell operation); no mixed route/shell name, revised intent,
  unmarked Process, generic Job/Graph or extension promotion. Process
  layouts must be nonempty; claimed effects retain the complete original
  versioned binding digest, Sandbox and DriverKey checks. No current
  physical driver lookup or grant required for this logical disposition.
- Exclusive Store restart without a claim uses the same intent scan.
  Positive original `ProcessSourceV1` gate proves that the OS launch
  cannot precede the original claim transaction. Missing claim alone
  proves nothing: reject contradictory source lease, quiescence/release
  or successful original ToolFinished. This is no-start of the source
  effect, not a claim that no transient Job metadata ever existed.
  Preserve native legacy *claimed* release compatibility; legacy
  unmarked no-start and unmarked Process remain held.
- Claimed effects require each existing exact positive release, including
  claimed no-spawn. A quiescence fact is not a substitute for release:
  consume it through `recover_source_process`/original source-effect
  settlement before whole-Run reconciliation; no synthesis or new
  physical proof. All Process intents count toward original possible
  effect/hazard, even read-only source grants. Recheck previous stopped/
  fenced exclusive owner, Store scope, direct original owner Input and
  authority segment, current Agent/Project writer and immutable layout,
  exact terminal attached Run. Retire only that Run's hazard, Input and
  accepted queue fact in one transaction, then original encrypted
  payload. Preserve original Turn, paid/provider receipts and uncertainty,
  Sandbox revision, other hazards and pending Inputs. Idempotent replay.
- Extend actual Actor lifecycle fixture, real fixed-command source driver
  and original Job runtime (no fake journal events). Lose Actor at actual
  ToolStarted ACK before claim and at actual ToolFinished ACK after the
  Process completed/reaped and its independent quiescence was committed,
  before the release hook. Reopen exclusive Store, unclaimed case without
  source-driver registry. Native-only reconciliation refuses both; physical
  recovery refuses unclaimed; claimed whole-Run recovery refuses until
  exact Process release consumes prior quiescence, with no new physical
  driver lookup. Then exact logical reconciliation, immutable failed
  Run/Interrupted or Succeeded original tool record, Inspected Input and
  queue, exact replay, unchanged Git index and later pending Input.
  Previous actual strict-containment no-spawn/success fixture remains.
  Fixture fixes only: choose normal priorities consistent with existing
  four-urgent fairness cap and explicitly release the temporary Git
  resolver before reopening its Store. No queue/owner-lock changes.

Validation (L5, locked/offline final source): Actor lifecycle 3/3
(15.62s, four deliberate caught Actor losses).
Host native/Process 2/2 (7.45s), native executable 1/1 (34.78s, both
Git layouts), Store Sandbox owner 4/4 (2.70s). Initial integration
filter matched zero tests; corrected to the actual Store library owner
suite. Strict all-feature/all-target affected Clippy, durable/minimal
all-target checks (existing feature-specific dead-code warnings), actual
CLI version/help and scoped fmt/diff passed. Full workspace, pinned Nix
and other native platforms not repeated.

Scope: exact direct embedding-host source Process route only. Original
proof is trusted, not inferred from direct Unix group absence or missing
PID. Actual OS loss inside arbitrary Process effects, unqualified driver
containment, general Job/Graph/extension dispatch, participant/shared/
forked admission and broader Run hazards remain held. Git-backed fixture
qualified on L5; other physical layouts/platforms not independently
qualified. No new CLI command or frozen 017 promotion.

Next: broaden reviewed source-aware Process/Job/Graph and extension
dispatch only with the actual independent containment/authority contracts;
then remaining Vault projection and host RPC/retention gates. Phase 3
remains underway.

## Previous local implementation delta — 2026-11-26: source-aware foreground Process Job dispatch

Parent `a58e39e1ede99a5ec0119380daa6d8dd57565c9e` (exact Process
receipt custody and independent recovery fence). Published AW main remains
`7b92686`. L5; clean at entry, Store v60, Git recovery v4 and product
0.15.0 unchanged.

- Connect the registered physical source driver to the original Process
  Job path, not a parallel direct-shell owner. `SourceProcessHost` builds
  the actual Agent, independent `SandboxExecution` and one existing
  `JobRuntime`. A typed `SourceProcessDriver` prepares inert launch pins
  for the exact effective source set and returns its independent physical
  witness; the witness and original driver remain held through positive
  quiescence and its Store commit. An ambient command rooted at a Sandbox
  is not a valid general containment driver. Grant publication and Agent
  opening remain separate explicit operations.
- `ProcessSourceV1` identifies the fixed direct host Process constructor.
  `SandboxExecution` admits only that exact single source Process route,
  with existing Agent/source/ToolBinding authority checks. The original
  ToolStarted intent, source claim, final fenced spawn and ToolResult
  settlement hook are retained. Complete approved source set required;
  caller write hints do not narrow custody. No fallback to ambient shell
  and no native filesystem capability opened by this Job runtime.
- The existing JobHost seals and claims its single node, attaches its own
  retained stream writers and dispatches the fixed registered executor.
  Source execution reuses the original fenced Process launch and finite
  worker; the actual Process terminal remains distinct from source proof.
  Failed/unknown source proof yields unresolved Job status, not a fabricated
  terminal or positive release. Original journal and source settlement
  owner remain authoritative. The existing JobShell handles result
  projection; the shell registry and JobShell use weak backreferences to
  avoid source-route/registry and runtime/ToolBinding ownership cycles.
- Narrow foreground-only surface: exact selected shell operation, local
  original Agent call, no dynamic router, ambient executable, stdin,
  background, wake, interactive or parallel/Graph construction. Ordinary
  shell/Graph paths retain their existing local bindings. No new schema,
  ledger, owner, kernel backend or model-facing CLI route.
- Extend the existing actual Actor lifecycle fixture with a registered
  reviewed fixed-builtin child through `SourceProcessHost`. Strict closed
  descendant requirement on direct Unix refuses before spawn, preserves
  Sandbox revision and records original no-spawn. Independently approved
  fixed-command success retains both Job streams, writes only its exact
  approved fixture source, preserves Git index, releases custody and
  advances Sandbox rev once. Original release replay requires no new
  inspection; Job runtime can drop and Store reopen; the pending native
  Input remains untouched until its actual later dispatch. No blanket
  Run/hazard acknowledgement or new Process no-start recovery.

Validation (locked/offline L5 final source): Actor lifecycle 3/3 (11.82s),
full adapter library 259/259 (1.38s), shared Process 8/8 (0.35s).
Host native/Process 2/2 (6.29s), actual native_source_rpc 1/1 (34.26s,
ordinary and linked layouts). Strict all-feature/all-target affected
Clippy, durable/minimal all-target checks (existing feature-specific
dead-code warnings), actual CLI version/help and scoped fmt/diff passed.
Full workspace and other native-platform qualification not repeated.

Scope: actual reusable embedding-host composition, qualified with a
reviewed fixed-command fixture and real Store/Actor/Job/Process. No
arbitrary shell containment implementation, no general Linux/Windows
closed-backend qualification, no CLI exposure or production mount-plan
promotion. The frozen 017 PID-namespace/Bubblewrap implementation is
unchanged. Physical driver proof is a trusted contract, not inferred
from process-group absence or a successful exit. Remaining general
source-aware Process, multi-node/interactive/background Job/Graph and
extension dispatch, independent physical containment drivers, and
original Process Run/no-start/queue recovery remain open.

Next: extend exact original Run/Input/queue reconciliation to supported
source Process facts, with the original route/no-start and independent
quiescence evidence (never infer from missing claims), then broader
reviewed driver and Job/Graph/extension qualification. Phase 3 remains
underway.

## Previous local implementation delta — 2026-11-26: exact Process receipt custody and independent recovery fence

Parent `a101dc572aff6c36cbc9cc97ebed0be456109524` (linked Git native
artifact recovery). Published AW main remains `7b92686`. L5, clean at
entry; Store v60, Git recovery v4 and product 0.15.0 unchanged.

- Close a live source-Process custody gap: `SourceProcessLease` now
  retains the actual original launch result (definite no-spawn/unknown)
  or the original PipeProcess receipt binding. Settlement consumes this
  lease after original journal recording; it cannot take a caller-supplied
  failure or another Process's terminal. The original adapter projects
  one opaque in-memory binding into its actual wait/terminate/interactive
  receipts, allocated only on opt-in; ordinary Process execution keeps
  no binding allocation. This is not another durable execution identity,
  semantic terminal/stop/occupancy fact, or Process lifetime owner.
  Foreign receipt/failure-kind refusal retains Unknown source custody.
- Independent driver quiescence callbacks return their held proof guard
  (generic RAII, no mandatory allocation). Retain it through the actual
  original source release or deferred positive quiescence transaction;
  then drop it. Finite, interactive and Vault-backed paths reuse one
  settlement helper. Known exit and non-Unknown stop evidence remain a
  necessary live-path check, never sufficient descendant/source proof.
  Proof refusal/panic leaves Unknown; the original physical Process
  result and output are not overwritten by source proof failure.
- `recover_source_process` is the trusted host consumer of the original
  `sandbox_recover_tool_source_effect_exact` owner, selecting exact
  canonical Agent/Turn/call/Sandbox, registered original logical DriverKey,
  local execution site, trusted host source and Process effect. The Store's
  exact recovery selector now checks allowed effect/source/site before
  recorded-proof or terminal replay, not just driver and Sandbox. Native
  Git recovery uses the same selector for Read/Write, with its existing
  physical proof unchanged; share original journal target coordinates.
  The registered implementation is acquired only when independent proof
  is needed, with the physical guard retained through settlement. Recorded
  proof/released replay uses the original immutable facts before requiring
  a driver lookup or inspection. Independent recovery may prove permanent
  quiescence without reconstructing a lost Process exit; never infer
  NotStarted from quiescence or replay the tool. No history, provider,
  broader Run hazard, admission or grant changes. No new schema/ledger.
- Extend the existing grouped Host source-Process test: actual missing
  executable settles only the captured no-spawn outcome; actual different
  successful Process receipt is rejected even after ToolFinished, leaving
  its original barrier and Sandbox revision unchanged. Registered recovery
  requires independent proof; missing registered implementation refuses
  without inspection; proof refusal on weak direct Unix terminal preserves
  custody; exact original fixed shell builtin terminal and independent
  host fence permit physical release. Held guard checks the actual original
  release/quiescence commit before Drop, including lost finite Vault
  awaiter. Exact wrong effect kind refuses even terminal replay; existing
  interrupted Turn and degraded-reopen replay preserve history/hazard.

Validation (L5 Rust 1.95.0, locked/offline, final source): Host
native/Process 2/2 (6.46s), adapter Process 29/29 (1.31s), shared
aw-process 8/8 (0.35s), actual native_source_rpc 1/1 (34.62s, ordinary
and linked layouts). Strict affected all-feature/all-target Clippy
(adapter, Host, Store, CLI), durable/minimal all-target checks (existing
feature-specific dead-code warnings), actual CLI version/help and scoped
fmt/diff passed. Full workspace, pinned Nix, native Windows and other
cross-platform qualification not repeated.

Scope: the trusted fixed-command fixture proves its own child quiescence
only, not arbitrary shell containment. No new strong Linux backend, no
Windows-native qualification, no physical proof manufactured from group
absence, cancellation or missing PID. General source-aware Process driver,
actual production dispatch and independently verified closed containment
remain held. The frozen PID namespace/Bubblewrap path is unchanged.

Next: compose an actual reviewed source-aware Process driver and production
dispatch through original Process/Job/Graph owners with independent physical
authority and minimum containment, failing closed where unavailable; then
exact broader Run/Input/queue reconciliation. Phase 3 remains underway.

## Previous local implementation delta — 2026-11-26: exact linked Git native artifact recovery

Parent `15f4f1678be1ba1b51edb79f12bc0e965e908215` (original claim-gated
native no-start recovery). Published AW main remains `7b92686`. L5, clean
at entry; Store v60, Git recovery v4 and product 0.15.0 unchanged.

- Extend the existing offline `native-source-recover` consumer only.
  Private approval v1 remains the ordinary-checkout path unchanged.
  V2 requires at least one repository with an explicit `linked` object:
  `{git_directory,git_identity,common_directory,common_identity,objects_identity}`
  alongside the existing exact `location`, `binding_rev`, `access`,
  original Store/Agent/Sandbox/Turn/call/base/artifact-root identities.
  Each identity is a volume/object pair. Ordinary siblings may omit
  `linked`; v1 cannot implicitly admit a linked checkout. No database
  schema, new effect owner, grant, or frozen Sandbox change.
- First linked cut deliberately supports the standard canonical absolute
  `.git` worktree pointer, per-worktree admin as direct child of
  `<common>/worktrees`, `commondir` equal to `../..`, and exact reciprocal
  absolute `gitdir` backlink. The common directory is `.git` beneath a
  separately approved private ordinary backing checkout disjoint from
  the complete native execution base, Store and artifact state. Require
  canonical directory paths, pinned checkout/common/admin/object IDs,
  nonaliasing observations and single-link bounded regular mapping
  files. Compare mapping bytes without following a different pointer.
  Reject nested common-directory indirection. Relative/nonstandard
  mappings, bare or overlapping backing layouts, aliases and unproven
  external/mount writers are not promoted. Operator independently
  guarantees permanent original worker quiescence and exclusive
  protection of all selected checkout/backing/artifact users through
  recovery; observations and advisory lock are not OS containment.
- Acquire the approved physical fence only after the original Store
  recovery owner authorizes the complete original effect selection.
  The actual Git SourceDriver independently verifies the durable
  materialization/source stamp (root, per-worktree admin, common and
  objects); new observed IDs cannot authorize a substituted backing.
  Reopen only the existing source-owned artifact namespace at the
  independently approved original state directory. Retain the host
  approval lease and layout pins, and the driver's verified Repository
  pins with the existing native capability through original settlement.
  Same protected Git exclusions and exact registered artifact cleanup,
  no ambient discovery/adoption, worktree removal, retention changes,
  tool repetition or broader Run/hazard acknowledgement. Immutable
  released replay needs no old checkout, backing or physical proof.
- Extend the existing real executable native-source RPC fixture to run
  its original complete lifecycle for ordinary and actual linked
  checkouts (private test fixture worktree, not a source-authoring
  worktree). The actual process is killed after native write while
  awaiting provider; original private Stage fault fixture remains.
  Refuse v1-only linked approval, incorrect admin/common/object IDs,
  each changed marker and a physically replaced object directory with
  identical object contents and its correctly refreshed observed ID;
  actual driver rejects the changed original identity. No artifact
  cleanup or Sandbox revision on refusal; original barrier remains.
  Correct v2 cleans only the registered artifact, preserves unowned
  file, both Git indexes, HEAD/tracked content and all mapping files.
  Terminal replay with both original checkout and backing absent;
  original whole-Run reconciliation and next pending Input only.

Validation (L5 Rust 1.95.0, locked/offline, final source): actual
native_source_rpc 1/1 (34.19s, both physical layouts), Host native/Process
2/2 (6.20s). Strict all-feature/all-target Host/CLI Clippy, durable-only
and minimal all-target checks (feature-specific dead-code warnings),
actual executable version/help and scoped fmt/diff passed. Full workspace,
pinned Nix and other native-platform qualification not repeated.

Next: independently evidenced Process quiescence/containment/recovery
and actual source-aware Process/Job/Graph/extension dispatch through
original runtime owners. Broader linked/backing layouts and legacy
unmarked no-start remain held; no general physical containment claim.
Phase 3 remains underway. Frozen dotlink unchanged.

## Previous local implementation delta — 2026-11-26: original claim-gated native no-start recovery

Parent `7ea0980b07fc9e14556d284435fd7dbf5bb96140` (reconciled handoff;
previous implementation `a747e78`). Published AW main remains `7b92686`.
L5, clean at entry; Store v60, Git recovery v4, product 0.15.0 unchanged.

- Positive original dispatch evidence, not an absent-claim heuristic:
  `ToolClaimRoute::NativeSourceV1` is the versioned trusted-host executor
  contract captured with the exact registered native Read/Write binding.
  Only the fixed, non-replaceable original native route advertises it;
  mutable router slots and ambient fallback never do. Native-only
  registration binds the actual SourceFilesystemRoute directly through
  the original adapter, with no second Tool/Process owner. Registry
  revalidation includes the contract. The real source executor still
  commits its existing complete-set barrier and original source-effect
  claim before native worker execution.
- The source-aware SQLite journal stamps the optional claim-route fact
  into the immutable original ToolStarted source evidence in its original
  admission transaction, using the live exact source execution binding.
  Both SQLite and JSONL reject caller-supplied claim-route evidence.
  Ordinary and legacy evidence deserializes with no marker; existing
  claimed effects still use original source identity/release, and marked
  effect admission checks the route against the live binding. This is
  additive journal evidence, not a grant, an extra durable receipt, or
  a new database schema. Old strict readers are not promised downgrade
  compatibility with newly marked journal records.
- Reuse the bounded original native-intent scan in exclusive owner
  startup and terminal whole-Run reconciliation. An unclaimed original
  direct native Read/Write is provably no-start only with its recorded
  fixed route, no claim, no quiescence/release fact, no contradictory
  original source-mutation lease and no successful terminal receipt.
  Existing exact Run/Actor/Input/Store scope, original writer epoch,
  current bound Git layout, hazard identity and terminal attachment gates
  still apply. Unmarked, revised, unsupported, foreign or contradictory
  intents remain held. Startup can attach the exact interrupted original
  Run; it does not admit another Input. Terminal reconciliation requires
  an exact ToolFinished or original interrupted Turn and every claimed
  intent's positive original release. Interrupted read-only no-start
  needs no write hazard, while interrupted write retains its original
  possible_effect/hazard until whole-Run reconciliation.
- `native-turn-reconcile` now reports `unclaimed_no_start` independently
  from `source_effects` (actual released claims). Original Input/queue
  disposition, idempotent payload retirement and exact hazard clearance
  remain in the same owner transaction. No manufactured physical release,
  automatic replay, provider/Turn rewrite, Sandbox revision, or new
  approval/grant. The per-effect physical recovery consumer cannot take
  custody of a never-claimed intent. Subsequent pending work still
  requires fresh approved live execution.
- Extend the real Git/Store/Actor lifecycle fixture: lose the Actor task
  at its actual ToolStarted observer, after durable intent acknowledgement
  but before native worker execution, for read and write separately.
  Drop/reopen the exclusive Store, require original Interrupted Turn,
  preserve immutable provider/Turn and pending Input, reject per-effect
  recovery, settle original Input/queue as Inspected, clear only original
  write hazard, replay without change, leave Sandbox/index/files unchanged,
  then fresh grant executes only the later pending Input. No synthetic
  journal rows or production fault hooks. This exercises exact task loss
  and Store restart, not OS kill inside native filesystem mutation or at
  this new pre-claim boundary. Retain the prior real process-kill executable
  regression for already-claimed native effects. Existing router and
  journal groups test fixed routing after slot clear and rejection of
  forged trusted-host route proof.

Validation (L5 Rust 1.95.0, locked/offline, final source): Agent lifecycle
3/3 (11.44s), actual native_source_rpc 1/1 (18.44s), Host native/Process
2/2, core journal 14/14, router 3/3, JSONL provenance 1/1 and SQLite
provenance 1/1. Strict all-feature/all-target Clippy across core, adapter,
Host, Store, JSONL and CLI passed. Durable-only and minimal all-target
checks passed with feature-specific dead-code warnings. Actual CLI
version/help, scoped rustfmt and diff checks passed. The initial CLI
binary filter selected zero tests; the corrected library run above is
actual Actor lifecycle evidence. Full workspace suite, pinned Nix and
other native-platform qualification were not repeated.

Next: exact linked Git checkout artifact/identity proof, independent
Process quiescence and containment/recovery. Legacy unmarked native
intents and unsupported Process/Graph/Job/participant routes remain held;
no generic no-start promotion or phase promotion. Frozen dotlink unchanged.

## Previous local implementation delta — 2026-11-26: exact whole-Run native recovery and Input/queue disposition

Parent `7b5dae500bcf19e1af98c92eedc1e31256eb12fd` (pre-tool restart
and native artifact recovery). Published AW main remains `7b92686`.
L5, clean at entry; Store v60, Git recovery v4 unchanged. No new
durable receipt, schema, effect owner or execution path.

- New original Store logical recovery consumer:
  `SessionStore::reconcile_native_turn(manager,canonical_agent,turn)`,
  actual offline `aw native-turn-reconcile --state-dir <existing-private-Store>
  <canonical-Agent> <original-Turn>`. No physical config selector
  or approval implied: each actual effect must already be released
  by its original owner (including explicit native-source-recover
  when necessary). Exact local OS principal/exclusive existing Store,
  current Agent Manage and Project writer/Session owner with original
  active writer epoch, exact bound open Git Sandbox/layout. Terminal
  attached original Run of a prior stopped/fenced owner-lock
  incarnation in the same Store scope, no live Run in the backing
  Session. Current live owner, unrelated/foreign Run, noncanonical
  Agent, attachment conflict or changed owner epoch refuses.
- Reuse the existing exact direct owner Run provenance from pre-tool
  startup compatibility: original first attempt, immutable prompt
  node and branch admission anchor, epoch, original Dispatching
  Input/prompt digest, original owner identity/process/Store scope
  and first owner authority segment (if recorded), no web/routing
  lineage. Preserve the existing pre-tool no-intent-only startup
  predicate. No generic no-start inference from missing claim.
- Scan the entire bounded original immutable Run journal. Every
  ToolStarted must be original direct local trusted-host non-Remove
  native Read/Write, unique exact original intent; original
  Sandbox/native driver claim, same complete named Git sources and
  original versioned binding digest, exact ToolFinished or original
  Interrupted Turn and actual immutable positive release. Missing/
  Unknown/unclaimed/mixed driver/unsupported intent, orphan terminal,
  revised tool or partial release refuses. ToolDenied is not a started
  effect. Compare actual write intents to original Run possible_effect
  and exact hazard root/session. Use the same claim binding validator
  as per-effect recovery, with a read-only durable binding selection;
  factual logical recovery does not require registered live drivers or
  checkout probes. Never release source barriers here or manufacture
  source settlement.
- In one original immediate Store transaction, settle only this Run's
  needs_inspection hazard with existing effects.inspected audit fact
  (or retain already-settled/no hazard), then use original Input
  and queue fact owners. Exact dispatching/Unknown Input becomes
  Inspected, never successful or retryable; existing terminal Input
  retained. Exact Accepted queue must match original Run process,
  Store generation, Input sequence/Turn/epoch/target/digest/priority/
  Session/branch and local site. Retire as Inspected, or Settled only
  if original Input was already factually Settled (missed queue ACK).
  Direct owner Input without queue supported; missing reserved qi_
  receipt refuses. Shared original claim validation/retire helper
  used by normal finalization too. No pending unrelated Input changed.
  One Agent revision advance for actual reconciliation, no write on
  exact terminal replay. Delete only original private encrypted
  queue payload after immutable terminal commit; replay can finish a
  missed unlink (original idempotent SecretStore delete). Return
  redacted `{turn,source_effects,hazard_cleared,input,queue,changed}`;
  hazard_cleared/changed indicate this invocation's mutation, not
  provider success or new authority.
- Do not rewrite original failed/interrupted/cancelled Turn,
  provider attempt/usage, retry policy or hints, source release,
  Sandbox revision, grant or other Run/import/coordination hazards.
  Generic Session journal acknowledgement now retains the original
  source-unaware layout gate; it cannot blanket-clear source-bearing
  hazards, even from a live source-aware journal. Existing legacy
  source-free inspection remains. No automatic replay, grant/open or
  source-bearing retry promotion. Explicit fresh live approval and
  grant still required for subsequent Input.
- Extend the existing actual native RPC fixture, not parallel mock
  owners: no-tool process kill + original unknown provider Run,
  production reconciliation/terminal replay instead of manual Input/
  queue inspection. Then real read (already released), native write
  with injected exact Stage reservation and unowned lookalike,
  actual process kill awaiting the following provider response.
  Original interrupted Run has both native intents, unknown last paid
  attempt, original Dispatching Input/Accepted queue and next pending
  Input. Partial-release whole-Run refusal preserves all custody;
  existing native-source-recover removes exact artifact only, releases
  original write and advances Sandbox rev once, but Run hazard
  remains. Exact whole-Run reconciliation clears only this hazard,
  retires original Input/queue, one Agent rev, no Turn/history payload
  rewrite; replay no changes. Fresh approved native root settles
  only the next pending Input. Actual Git HEAD/index/tracked contents
  preserved. Existing real Host lifecycle also checks generic
  acknowledgement and same-current-owner whole-Run refusal.
  Crash after real write before final Run settlement is qualified;
  actual OS loss inside native filesystem mutation remains separate.

Validation (L5 Rust 1.95.0, final source): actual executable native
RPC/crash/whole-Run recovery 1/1 (18.62s), including no-tool and
post-native-write process kills, partial proof refusal, original
Input/queue disposition, idempotent replay and subsequent pending
Input only. Agent lifecycle 3/3, Store Sandbox 4/4, Actor Input
admission 2/2, Store queue 8/8, original recovery 2/2, Host native/
Process 2/2, full Actor owner 46/46. Initial type-check corrections
used the original Transaction for release lookup and imported the
existing SecretStore trait; final check passed. Strict all-feature/
all-target Store/Host/CLI Clippy, durable-only and minimal all-target
checks (existing feature-specific dead-code warnings), full all-feature
CLI build (56.59s incremental), actual version/help smoke, scoped
rustfmt/diff and signed checkpoint. No full workspace suite, pinned
Nix or native-platform qualification repeated. No real user source
or provider effects.

Next: narrow unclaimed ToolStarted proof/recovery only if actual
original source route/no-start can be established, including
journal-boundary loss before claim. Also qualify linked checkout
artifact proof and independent Process quiescence/containment.
Current direct native lifecycle now has explicit startup, live
withdrawal, pre-tool/claimed-effect restart, per-effect physical
recovery and whole-Run/Input/queue reconciliation. Do not create
alternate recovery ledgers or broaden held shared/participant,
Graph/Job/Process/extension execution. Frozen dotlink unchanged.

## Previous local implementation delta — 2026-11-26: pre-tool restart and exact native artifact recovery

Parent `3e4132bf9b646e45e26b5b62e22f5699c09a911b` (live withdrawal);
published AW main `7b92686`. L5, clean at entry. Store v60, Git
recovery v4 unchanged; no new execution owner or receipt ledger.

- The exclusive owner startup compatibility gate previously refused
  every unresolved source-bearing Run lacking an original source
  claim, including process loss during its first provider request.
  `require_pre_tool_run_in` accepts only exact direct owner Input
  provenance with no ToolStarted/ToolFinished/ToolRevised, no possible
  mutation effect, no unresolved Run hazard, original first attempt
  and no routing/web dispatch. Require original Store/owner-lock
  incarnation, exact prompt/branch anchor/revision/writer epoch,
  original immutable Dispatching Input and owner identity; if an
  authority segment exists it must be the single exact first owner
  Input segment. No current grant, provider or SourceDriver needed
  merely to reconstruct the interrupted Run. Direct/staged modes
  remain quiescent-only; the existing claimed-effect recovery gate
  remains unchanged. Original Store recovery reconstructs a failed
  Turn with unknown provider usage/attempt, not a new attempt or
  a fabricated provider result. Original Input/queue uncertainty
  remains independently inspectable; no automatic replay or retire.
  **Unclaimed ToolStarted remains held**, even a native/read intent:
  absence of a source claim alone is not physical no-start proof.
- Add `SandboxToolRecoverySelection` and
  `sandbox_recover_tool_source_effect_exact` sharing the original
  recovery transaction with the generic SDK method. Exact original
  driver and optional Sandbox selection is checked before consuming
  any recorded quiescence or immutable release. No cross-driver
  replay. Existing `GitNativeSourceResolver::recover` and configured
  recovery share the same physical inspection/custody implementation.
  Registered typed native/Git driver selection is lazy for missing
  physical proof; released replay needs no checkout or artifact
  namespace probe. Recorded quiescence retains its original Store
  binding revalidation/release path. No second cleanup mechanism.
- New actual offline command:
  `aw native-source-recover <private-recovery-approval.json>`.
  The strict v1 file is in the **original private artifact state
  directory**, whose identity is independently approved. Fields:
  `{version,store_directory,store_id,store_generation,manager,agent,
  sandbox,turn,call,base,base_identity,artifact_state_identity,
  repositories:[{location:GitSourceLocation,binding_rev,access}]}`.
  GitSourceLocation is `{name,repository,repository_identity}`;
  directory identities are volume/object pairs. Exact local OS
  principal/exclusive existing Store, current Agent View and Project
  writer authority, original tool journal/claim and original driver
  required. Private advisory approval lease across operation; match
  exact original complete named source set, current binding revisions
  and access ceilings, original base and physical identities. First
  physical recovery consumer deliberately supports only private
  ordinary checkouts (one base or named children), with contained
  Git administration and disjoint Store/artifact roots. Linked
  worktrees/other drivers not promoted. Independently trusted host
  must ensure permanent quiescence of original native worker and
  actual original artifact namespace custody, excluding surviving/
  external writers, aliases, mounts, other Stores and backing users
  throughout. Exclusive Store/pins are not kernel containment or
  sufficient evidence of arbitrary Process death. No creation of a
  missing artifact namespace; original driver verifies exact backing/
  materialization, protected Git paths and actual existing registry.
  Cleanup only exact owned artifacts using original lower capability;
  preserve unowned lookalikes. Guard and pins through original
  release/Unknown settlement. Terminal replay matches original
  Agent/Turn/call/Sandbox/driver without re-running physical proof
  or requiring old checkout. Outcome is explicitly source_effect_only;
  no whole-Run hazard acknowledgement, queue disposition, new grant,
  activation, tool retry or modification of the original Turn.
- Extended existing executable fixture (one private Store, Git
  checkout, loopback provider): actual process kill during first
  provider request of a new Turn, no tool intent; reopen preserves
  interrupted_unknown/unverified provider attempt, exact Dispatching
  Input/Accepted queue, later pending item. Original explicit Input
  and queue inspection (not provider/no-effect proof) lets a fresh
  independent approval dispatch the next Input. At real private
  Stage fault fixture boundary (reserved/finalized record and actual
  owned stage file), actual native write leaves source custody
  unresolved. Restart and offline recovery wrong artifact identity
  refusal, exact cleanup, unowned lookalike retained, original
  source barrier released, one Sandbox rev advance, history
  unchanged; wrong Sandbox/driver replay denied, exact released
  replay with checkout temporarily absent succeeds. No fixture DB
  row fabrication, real provider credentials or user source effects.

Validation (L5 Rust 1.95.0, final source): expanded actual executable
native-source RPC/recovery 1/1 (14.78s), including original no-tool
Run process loss and separate real native write with fault-injected
original artifact record. Initial fixture comparison used a HistoryState
without PartialEq; compare the same serialized history instead. Initial
queue-priority fixture accidentally used negative (urgent) priority;
corrected to positive later priority. Both corrections are test-only.
Host native/Process 2/2 (7.71s), Store Sandbox 4/4, source barrier 1/1,
Actor 46/46 (46.71s), Agent lifecycle 3/3 passed. Strict all-feature/
all-target Store/Host/CLI Clippy, durable-only/minimal all-target checks
(existing feature-specific dead-code warnings), full all-feature CLI
build (48.13s incremental), actual version/help smoke, scoped fmt/diff
and signed checkpoint. No full workspace, pinned Nix or native-platform
qualification claimed. Actual process loss during a native mutation
was not simulated in the executable test; the existing Host interrupted
custody suite also passed. No broad Run-hazard or containment promotion.

Next: original whole-Run hazard and custody reconciliation using
complete original native effects/proofs; handle unclaimed ToolStarted
only with actual original route/no-start evidence, never merely
absence of a claim. Production explicit original Input/queue
disposition and physical recovery of linked layouts/Process sources
remain separate; no blanket inspection acknowledgement, Process
containment or source-aware shared/Graph/Job execution promotion.
Frozen physical Sandbox unchanged.

## Previous local implementation delta — 2026-11-26: live native source withdrawal and cooperative Turn cancellation

Parent `c963f43d4143b5a663cf9940f2e51269f3914b9f` (production
configured native source-root stdio). Published AW main `7b92686`.
L5 only, clean at entry; no new durable schema or execution owner.

- `NativeSourceApproval::request_withdrawal` is monotonic, nonblocking
  withdrawal of this one independently selected live policy. The shared
  atomic fence is checked after acquisition of the original read guard:
  new admission fails immediately, already admitted guards retain the
  actual decision/pins through the original factual worker settlement.
  Existing async `revoke` first withdraws then drains those guards via
  the original write lock. Neither operation claims physical Process
  stop, and neither mutates durable SandboxGrant evidence. The revoked
  in-process owner can never be reactivated. Nonblocking withdrawal may
  retain the decision/pins until explicit drain or owner destruction.
- The explicitly configured native root returns the same Git host
  approval as a narrow `LiveSourceWithdrawalPort`. Only that bound
  local stdio mode advertises `native_source_withdraw`; strict empty
  object params, no target/ref/path/provider/revision/recovery selection.
  Reader thread invokes the one live decision and signals the existing
  active cancellation token, if any. Response states
  `{admission:"withdrawn",newly_withdrawn:bool,cancel_requested:bool,
  durable_grant:"unchanged",note:...}`. No "stopped" or "drained"
  acknowledgement; no new persisted withdrawal receipt or grant/Agent
  mutation. Repeated distinct-ID withdrawal is monotonic/idempotent;
  duplicate frame identity rejected before the port. Existing queued
  items are not deleted or requeued, no auto resume/renew. New custody
  crossing during withdrawal can remain uncertain at its original
  boundary; never assert such a race is a no-effect disposition.
  Editing/removing private config alone remains insufficient to withdraw
  an existing live decision; new process startup still needs fresh
  independent approval and explicit grant CAS. This host control is
  not available to model tools, shared participants or remote peers.
- Move the original bounded connection-local request ID/budget check
  from the response loop to the original stdio input reader, before all
  concurrent live operations including abort. Single bounded identity
  set; ordered Rejected response through the same channel. Previously
  an invalid duplicate identity could reach a concurrent port even
  though the response loop rejected its result. Existing strict
  parameter validation and original durable operation receipts remain.
  No new transport queue or durable request ledger. Live operations
  still use the bounded reader lane; no claim of hard real-time stop or
  bypass of reader backpressure.
- `AgentSessionController::run_once_verified_with_cancel` and
  `Service::run_once_with_cancel` pass the existing trusted host token
  into the original default-provider/verified-Input Turn path. Existing
  selected-provider/participant restrictions retained. Replace stdio
  Actor step's outer select (which dropped the active future) with this
  cooperative path. A signal is not a provider-side cancellation proof;
  attempted paid work records its actual failed/cancelled attempt and
  unverified usage. Already-started native blocking work retains its
  original lease/guard until factual completion, or Unknown requiring
  recovery. A cancelled Turn may still have original independent
  hazards; protected-output disclosure validation is not weakened.
- Extend actual executable/loopback fixture: rejected duplicate and
  malformed withdraw, actual dispatched provider request, withdraw while
  active, distinct-ID repeated withdrawal, factual cancelled Turn and
  unverified original attempt, no more model dispatch, next Input
  remains pending, durable grant still active at original revision,
  unchanged original Git state. Extend existing detached native worker
  test: immediate withdrawal denies new admission before drain,
  existing worker still owns exact source mutation barrier/guard
  through factual worker settlement; no synthetic ToolFinished.
  Existing concurrent constructor test also verifies duplicate ID
  cannot reach its actual port.

Validation (L5, Rust 1.95.0): actual executable native source RPC
1/1 (9.09s), including live withdrawal during actual seventh provider
request, duplicate/malformed refusal, repeated withdrawal, cancelled
original Turn with unverified provider usage, one pending Input left,
no more dispatch and unchanged grant/Git state. Headless 8/8 (duplicate
concurrent constructor blocked), Actor owner 46/46, Agent lifecycle
3/3, Host native/Process 2/2 (immediate withdrawal + detached worker
drain), prior stdio integration 3/3, Core journal 14/14 passed.
All-feature/all-target type-check and strict affected Core/Host/CLI
Clippy, durable-only/minimal all-target checks (existing feature-specific
dead-code warnings), full all-feature binary build (51.06s incremental)
and actual version smoke aw 0.15.0, scoped fmt/diff and signature.
No complete workspace suite, pinned Nix or native-platform qualification
claimed. No real provider or user source effects.

Next: original incomplete-source Turn restart reconciliation and
production independent native artifact/Process recovery proof
acquisition. Live withdrawal is separate from durable grant CAS and
does not give physical stop or recovery proof. Broader source-aware
Process/Graph/Job, shared Agent/participant access-generation cutover
and OS containment remain held. Store v60, Git recovery v4 unchanged.
Frozen physical Sandbox unchanged.

## Previous local implementation delta — 2026-11-26: production configured native source-root stdio

Parent `1215c2e3c7c9e63c475a271099f266f34714c59a` (queue/history
correction); published AW main remains `7b92686`. L5, clean at entry.
Original source-aware Actor, journal and Git native route from e34da44
now consumed by the actual CLI, not a second owner or scheduler.

- Workspace-feature startup:
  ```text
  aw rpc --agent-stdio --agent-actor-owner --state-dir <existing-private-Store>
    --session-id <exact-ID> --session-branch <ID-or-name>
    --agent-native-source-root <existing-private-approval-directory>
    --agent-native-source-grant-rev <expected-grant-revision>
    [--agent-native-source-open-rev <expected-Agent-revision>]
    --tools-mode read-only|rw --tools-allow <explicit-native-tool-names>
  ```
  The explicit grant CAS is required (0 only for first grant); new
  process authority is fresh, not reconstructed from persisted grant.
  Held Agent additionally needs explicit matching Manage-authorized open
  revision. Already-open intent alone gives no live authority; open
  flag optional there, still CAS if specified. Startup does not create
  a Store/Agent/Session, infer a grant, resume an ambient root, or
  dispatch an Input. No context/layout transfer, implicit model setup
  wizard, shared provider, routing, project-resource/skill/system
  overrides, subagents, MCP/extensions, shell, Remove, Graph or Process
  route. No other optional checkpoint/Sandbox/Vault admin capability in
  this initial narrow execution mode. Exact saved local Session ID
  required; branch selector resolves to the exact canonical Agent
  pinned by the independent config. Other RPC modes remain unchanged
  except raw prompt now truthfully disabled at the transport gate for
  all bound Actor owners, including templates.
- `native_source_root::Selection::activate` selects the existing
  Session/Agent/active writer through the authenticated local OS owner.
  Checks exact saved cwd/tool root/system/provider destination (no
  transfer), explicit native tool mode/unique allowlist, original
  open/held CAS, current grant revision, read-only original history/
  reconciliation state, private canonical state/approval dirs and
  physical/lexical separation. Reuse the existing strict v1
  `git-native.json` approval format and
  `GitNativeSourceResolver::provision_configured_approval_with`;
  callback checks the exact selected Agent, Sandbox, full source set,
  immutable layout, actual same stable owner identity (configured
  actor is local authenticated principal or original Session owner),
  writer and access ceiling before Git checkout/artifact probes.
  Registered actual Git and native filesystem drivers only. No
  persisted policy minting or new source schema. Host independently
  excludes other writers/users, aliases, mounts, backing/private state
  access through execution and interruption, as with existing native
  approval; no kernel containment claim.
- Existing configured provider selection (including separately
  authorized local/OAuth/server-account provider selection), current
  live host decision, explicit grant CAS, `build_execution`, optional
  explicit Agent-open CAS, `activate_with_source`, original history/
  SessionHandle and `Service::attach_for_agent_with_source`. Existing
  Host receives that actual Agent and Actor owner; bypass only ambient
  tool construction and duplicate tool-free RPC Runtime attachment.
  Same `aw::headless::serve_stdio`, original encrypted queue, step,
  query, inspect/disposition, cancellation, state/messages operations.
  No event router/automatic wake, new resource admin ports or model
  tools registered. RPC cannot choose policy paths, versions, provider,
  source set, Actor, grant or recovery selectors. Explicit grant and
  Agent open are original separate durable mutations: a subsequent
  startup failure can leave a factual grant/open intent, but no live
  policy or executable route survives failed startup/process exit.
  Do not silently roll back these facts or retry effects. Observe
  current revisions using original Store/SDK owners before startup.
- Existing native approval is a live in-process decision from a
  protected configuration snapshot. Editing/removing that file alone
  does not withdraw an already-live decision. Restart requires fresh
  configuration including actual current Sandbox rev after writes and
  a fresh explicit grant CAS. No new live withdrawal endpoint or
  incomplete-Run proof; separately qualify next. Normal source-unaware
  activate still denies. Original native tool fences and factual
  settlement unchanged.

Validation (L5 Rust 1.95.0, final source): actual executable
native-source RPC 1/1 (7.35s) with private Git/SQLite fixture and
loopback SSE provider, no real credentials. Ordinary resume, missing
grant CAS, held/stale open, shell selection, unrelated admin flag,
wrong physical root identity refuse before first grant/model; valid
startup runs real read/write and leaves second Input queued; stale
Sandbox/grant approval refuses; fresh approval/regrant on restart
settles original queued Input once, then idle. Exact two native tools
at provider, raw prompt disabled, no extra model dispatch, unchanged
Git HEAD/index/original tracked content; durable grant revisions 1/2.
Headless 8/8, prior stdio integration 3/3, Agent lifecycle 3/3 passed.
Strict all-feature/all-target CLI Clippy, durable-only/minimal
all-target checks (existing dead-code warnings), full all-feature
executable build (47.08s incremental), actual version/help and
Actor-owner required flag smoke, scoped rustfmt/diff passed.
Initial routing-option type-check correction was completed before
final validation (role/lineage are defaulted strings, not optional
route selectors). No full workspace test-suite, pinned Nix or
native-platform qualification repeated.

Next: explicit live withdrawal/stop and original incomplete-source
Turn recovery, including independent physical native artifact proof.
Do not promote broader source-bearing Process/Job/Graph/extension
dispatch or general shared/participant/forked source execution.
Legacy participant Agent ACL/access_generation cutover remains a
separate qualification item. Store v60, Git recovery v4 unchanged.
Frozen dotlink physical Sandbox untouched.

## Previous local implementation delta — 2026-11-26: reconcile committed queue revision and local history projection

Parent `e34da446d08157a87cac72a65175511fb34c5905` (live native
source Actor/Turn admission); published AW main remains `7b92686`.
L5, clean at entry. No new durable schema, receipt, owner or mode.

- Reproduced both earlier Actor qualification failures with retained
  pre-native-change test executable `aw-0e4d37c92bc526ba` (mtime
  2026-11-25 12:13 UTC; lacks the new native Actor test), with the same
  assertion/permission failure sites. Exact parent source comparison
  confirms the queue acceptance and Agent ACL binding paths were
  unchanged by e34da44. The old binary is historical reproduction,
  not a rebuilt or cryptographically attributed exact parent.
- Ordinary encrypted queue publication in the original immediate
  transaction now requires exact branch and open lifecycle (held
  admission still permits staging/queueing), checks optional original
  Agent revision, appends the Pending fact and advances the same
  branch's authoritative Agent rev once. No schema, new index or
  receipt. `actor_queue_enqueue_minted_at_revision` shares the original
  owner with existing unconditional/direct enqueue APIs. Self and
  delegated-parent jobs_send compatibility CAS now reaches the
  actual transaction; normal additive model-facing input has no CAS
  requirement. Original prior exact request replay still occurs
  before fresh CAS; rejected or repeated custody does not advance
  rev. Delegated capacity reservation/cleanup unchanged. Prepared
  construction and staged input Send retain their original publication
  owner and rev behavior, so no double increment or per-item rev fanout.
- Shared Session/Agent regression now demonstrates Session
  participation alone cannot read the exact Agent binding; explicitly
  grant View+Submit via the existing Agent ACL/HistoryGrant owner.
  No automatic synchronization, grant broadening or public Session
  authority resurrection. This uncovered actual duplicated history
  after same-Agent audience expansion: the current HistoryBase may
  seal the Agent's own local span for disclosure/retention, but it is
  not a second inherited data prefix. Reuse the existing self-span
  skipping selector (renamed `inherited_base_for_branch`, bounded)
  for effective history and factual Turn provenance as well as sealing.
  Verify actual inherited spans as before; append the original local
  projection once. Existing exact settled-Turn lookup, local immutable
  nodes, HistoryGrant pointer, retained seals and manifest authorization
  are preserved. No new persistence or lazy writes. Extend existing
  real fork lifecycle with inherited seed, local Turn, new audience,
  exact original provenance and refork; both Turns appear once.
- The older explicit participant dispatch still uses its legacy
  Session participation/audience evidence. This slice corrects the
  fixture's independent Agent binding grant and actual history owner,
  not a full legacy participant execution/access_generation cutover.
  Keep that separate qualification item; do not infer source-bearing
  or shared execution from the corrected test. Native source execution
  remains deliberately exact owner-only.

Validation (final source, L5 Rust 1.95.0): full Actor owner suite
46/46 (44.06s; both previous failures now pass); History owner 4/4
(2.38s), Store queue 8/8 (13.01s), staged input plan 1/1,
checkpoint owner 4/4, Agent lifecycle 3/3 (actual native source Turn/
restart included), stable child lifecycle 2/2. Strict affected
Store/Host/CLI all-feature/all-target Clippy, durable-only and minimal
all-target checks, full all-feature CLI build (35.94s incremental)
and actual version smoke `aw 0.15.0` passed; prior link timeout resolved.
Existing feature-specific dead-code warnings remain. Scoped rustfmt/
diff and exact signed checkpoint. No full workspace test-suite,
pinned Nix or cross-platform qualification claimed. No parent rebuild;
historical earlier-binary reproduction and source comparison as above.

Next: explicit production configured Git source-root activation
through the existing CLI/stdio owner, without ambient root realization
or implicit grant/admission. Reuse `GitNativeSourceHost::build_execution`,
`SandboxExecution`, original SessionHandle and Actor service. Keep
live withdrawal and incomplete-Turn recovery, legacy participant
Agent ACL/evidence cutover, broader Job/Process/Graph/extension
containment and independent physical recovery held until individually
qualified. No frozen dotlink changes.

## Previous local implementation delta — 2026-11-26: live native source Actor/Turn admission

Parent `7b926864bd0aa1a733323933f56eacdf68b88e72` (formatting)
and `fdcdb549` (EventInput forwarding) are signed, published to AW main;
the worktree was clean at entry. L5 only. No new schema (Store v60),
receipt ledger, Actor, queue, execution or tool registry owner.

- Add the owner-local `SandboxExecution` scope: explicit trusted-host
  acquisition of the live independent policy guard on every admission,
  exact original Agent/actor/StoreScope and writer epoch, current
  registered native tool authority (weak identity, exact snapshots),
  isolated bound Sandbox, original named binding/grant/ACL ceilings,
  and exact immutable Session layout. Require all approved bindings,
  matching execution site, no shared Session/Sandbox/layout, no
  unresolved layout reservation, and unleased complete source set
  before new Input/Turn. No source-unaware execution gate is widened.
- `agent_open_with_source` is explicit Manage/CAS under live policy,
  not approval provisioning or implicit admission on activation.
  `activate_with_source` returns the original SessionHandle, carrying
  that scoped acquisition. Persisted open intent survives restart
  but is not live authority; a fresh configured host decision and
  durable grant publication are needed. Original held admission,
  source-free activation, factual close and retirement remain.
- Existing Actor queue claim, Input prepare/accept/dispatch and
  original journal begin recheck current scope; begin requires the
  exact original Dispatching Input (branch anchor, Turn, epoch and
  prompt digest), never an ambient prompt. Original context and
  disclosure gates are retained; journal authority/model/tool starts
  acquire the live policy through their Store transaction. Existing
  actual native effects keep their own live ToolBinding admission
  fence and physical realization guard through effect custody.
  Factual terminal records are not conditional on current approval.
  The source scope is direct native-only; participant authority,
  steer/interrupt/freeze/resume, argument revision, retry/routing/web
  submission and non-native tools do not acquire new source effects.
  Cancellation remains supported by the original owner.
- Correct original tool intent observation for the first owner Input
  segment without participant evidence: corroborate the Run identity
  with the immutable historical Dispatching Input, produced-from
  branch anchor, prompt node/digest, writer epoch and exact Input
  segment identity. No ACL inference or new durable evidence.
  Preserve the original recovery path for journal-linked source
  custody even if persisted admission was open. Broader unresolved
  Run recovery without an original source claim is still held.
- Existing `GitNativeSourceHost` builds the native route and exact
  execution scope together. Acquire actual live approval, verify
  original registered driver and Git materialization pins plus base
  identity before Store admission. This is an independently controlled
  layout, not OS-level containment; no physical proof promotion.
  The original `HostAgentActivation` now consumes the scope, either
  using already-open intent or explicit Manage/CAS opening. No new
  worker or alternate inference loop. No CLI flag activates a
  source-bearing root yet.
- Real configured Git-backed Actor test: deny before grant and while
  held, deny source-unaware activation and journal begin without an
  original Input; first direct Actor Turn executes read/write against
  actual checkout (Git index unchanged), next original queue item
  stays pending on hold and live revocation; reopen Store preserving
  open intent, observe the actual new Sandbox rev after write, create
  fresh independent approval, reject stale persisted grant, publish
  new grant by CAS, activate existing host worker and settle original
  queued Turn once; factual close. No fixture-only authority shim.

Validation: focused real native Actor lifecycle 1/1 (8.13s), grouped
Agent lifecycle 3/3, Store Sandbox 4/4, Host source Process/native 2/2
passed. Broader original Actor suite 44/46: two failures in unchanged
legacy paths, `jobs_send_agent_queue_is_replay_safe_and_revision_fenced`
(expected stale Agent revision Conflict) and
`shared_session_submit_keeps_one_agent_branch_and_uses_participant_provider_authority`
(Session-only permission setup cannot read the Agent binding). The
failure sites are outside new native scope; baseline was not independently
re-run, so neither failure is certified pre-existing or dismissed.
No weakening of those checks or unrelated fixture changes. Strict
all-feature/all-target Store/Host/CLI Clippy and durable-only/minimal
all-target checks passed (existing feature-specific dead-code warnings).
Full all-feature CLI binary link exceeded the 180s time budget; stopped
without a new executable/version claim. All-target Clippy/type checks
passed. Pinned Nix/native-platform and cross-repo qualification not repeated.

Next: investigate the two legacy Actor qualification failures before
broader release. Explicit production configured source-root activation
through the original CLI/stdio owner is the next implementation slice,
followed by live withdrawal/stop and original restart reconciliation of
incomplete source-bearing Turns.
General shared/forked/multi-source-policy dispatch, source-aware
Job/Process/Graph/extension execution and physical recovery proof
remain independently held. Do not treat this direct native scope as
a generic containment or provider-fence implementation. Git physical
verification is intentionally conservative per admission; reuse of
verified live pins without redundant full Git probes remains a hot
path optimization, subject to preserving exact current mapping proof.

## Previous local implementation delta — 2026-11-26: reconcile EventInput journal bridge and formatting

Parent `b8564e3047e4cc180e6bc935dbbf046584236739` (authenticated
Sandbox source setter) was independently verified published to main.
User explicitly authorized reconciliation of the whole previously dirty
worktree. L5 only.

- Read-only audit identified 41 modified tracked files: 38 exact
  rustfmt-only outputs from existing committed source, three actual
  EventInput journal adapter changes. Comparison normalized both HEAD
  and worktree versions with the same Rust 1.95.0 rustfmt (1.9.0);
  output equality, not whitespace-diff heuristics. Earlier dirty-path
  ownership inference was wrong: no separate unfinished UX, resource
  CLI or networking implementation was present in those changes.
- Phase 2 cutover `e0c6bb31` already calls
  `Agent::bind_event_input/clear_event_input` from the original Actor
  queue; `bd18dcd` already owns durable EventInput scope/one-time
  binding in SessionHandle. The three forwarding edits were omitted
  from signed history. Earlier full CLI checks consumed these working
  copies, so clean published source lacked the required methods.
  Reconcile them together: trusted-host Agent delegates to its existing
  TurnJournal; default bind fails closed for unsupported backends,
  matching clear is idempotent; SQLite SessionHandle delegates to
  its original scope validation and pending hint consumed in begin.
  No new Event, queue, journal, grant, schema or execution owner.
- Complete stable child Agent's BudgetJournal adapter in
  `src/subagents.rs`: forward both methods directly to the original
  journal, without altering delegation reservation or settlement.
  Extend the existing real stable-child lifecycle fixture, not a new
  scheduler: use actual future-only Event subscription, source
  publication and accepted EventInput, the existing trusted Actor
  queue/wake bridge, original budgeted child Turn and result Event.
  Same delivery enqueue replay deduplicates; original source Event ID
  becomes descendant causal root, hop increments once, actual
  delegation attempts account for the one extra Turn. Next ordinary
  continuation has no stale causal root/hop. Existing legacy coalesced
  wake, ordinary continuation and stable child close still exercised.
  Generic Event scheduling beyond that trusted bridge remains out of
  scope. First test observation incorrectly opened an active child
  Session; use the original branch-settlement observation, and the
  source Event's actual ID (fresh root is implicit until delivery).
- Correct the known durable-only non-workspace binary compilation
  failure in the same child adapter file: the workspace-only private
  artifact state directory assignment now has its existing workspace
  feature guard. Service::new still denies tool-enabled children
  without workspace support. No runtime permission change.
- Separate exact 38-file formatting commit from functional correction.
  No additional formatter churn, reserved UX plan changes, reset,
  stash, destructive cleanup, or unrelated feature changes.

Validation: Agent core journal integration 14/14; Store Event causal/
cutover 2/2; original Actor queue 1/1; Agent Jobs wake/disclosure 1/1;
stable child lifecycle 2/2 (including actual accepted EventInput and
ordinary subsequent Turn). Strict all-feature/all-target Core/Store/CLI
Clippy, durable library, minimal all-target, full binary build and
scoped rustfmt/diff passed. Reproduced durable-only missing workspace
field compile error, restored feature guard, then durable-only
all-target check passed (existing feature-specific dead-code warnings);
final strict Clippy, child lifecycle 2/2 and full binary build passed.
No whole-workspace full test suite, pinned Nix/native-platform
qualification or unrelated inventory-test rework claimed.

Next: the earlier journal/resource CLI dirty-path blocker is resolved
by this reconciliation. Recheck current ownership at the next turn
and prioritize original live source-aware Actor/Turn admission under
independent current host authority. Do not infer active concurrent work
from historical dirty-path lists. Phase 3 remains underway; Store v60,
Git recovery v4 unchanged. No new physical containment proof.

## Previous local implementation delta — 2026-11-26: authenticated Sandbox source setter

Parent: `6cdfd88d9fc65792abc4f6216d0016ab34b7bc60` (source
release), signature verified. Original Agent/Turn journal and resource
CLI owners remain occupied. Independent production host surface,
L5 only. No source-bearing runtime activation.

- Complete the narrow Git-backed unused-Sandbox portion of sealed
  SPEC §25.4 `sandbox.sources.set` through the existing authenticated
  local stdio transport (`sandbox_sources_set`). Explicit workspace-
  feature startup `--agent-sandbox-source-approval <file>` requires
  `--agent-actor-owner` and the existing exact local SQLite Session,
  tools-off/no MCP/subagents/extensions guard. Default disabled.
  Real Host verifies original Actor/Agent and writer epoch at actual
  dispatch; the original Store checks current Project authority and
  quiescent/unused isolated Sandbox. Dispatch serialized **after**
  transport request-ID/budget/parameter gates, not speculative
  concurrent input reader execution. Hello advertises only the
  explicitly enabled setter; no new model tool or resource owner.
- Exact wire params `{ref,name,binding,rev}`. Explicit null is named
  removal; omission refuses. Non-null
  `binding:{source:{driver:DriverKey,source_ref},checkpoint:"required",
  access:"ro"|"rw"}` is only the opaque typed source identity and
  requested maximum policy. Nested and top-level unknown fields
  refuse; no version, path, retention locator, configuration selector,
  destination Project, physical target, attach/replace override or
  recovery/continuation mode from RPC. Independent host selects
  exact incoming retained version and attach/replace mode; match
  every logical field and original positive revision. No implied
  SourceRef disclosure or mount/runtime grant.
- Reuse the existing private v1 attachment/replacement or named-release
  approval file, no new policy schema. Read exactly one strict typed
  variant under its existing bounded exclusive advisory file lease
  at activation and anew per request; retain actual lease through
  the original Host/Store effect, publication/Unknown or terminal
  replay. Current approved file may be renewed by trusted cooperating
  host writer; invalid/missing/busy or mismatching policy fails closed.
  Original canonical current Project and Store scope/manager matched.
  Approval, destination and origins must not overlap bound Agent
  execution paths, in addition to existing Store/approval exclusions.
  Actual driver/pins verify original source/materialization identities
  and whole layout, with extra bound layout exclusions. Host still
  independently excludes other users, physical aliases/mounts,
  ancestor/external writers and backing/retention/private-state users
  through operation and interruption; no new kernel containment proof.
  Closed-retention approval is not a setter approval. Same shared
  loaded approvals and existing materialize/release owners used by
  offline commands; do not duplicate physical implementation.
- Both incoming effect modes share original semantic receipt namespace
  `rpc:stdio:sandbox-sources-set:<request-id>`. Exact existing fingerprint
  includes Sandbox, revision, complete host-selected anchor and attach/
  replace mode; replay cannot substitute a new version, mode or target.
  Only fresh or exact Applied replay in RPC; unresolved or Rejected
  refuses. Existing offline `sandbox-source-attach` / `sandbox-source-replace`
  accept explicit `--agent-rpc-invocation` only with recover, abandon or
  replacement continuation, using the original raw RPC ID and approval.
  No replan or fresh effect under this namespace. Removal retains
  original name/revision/descriptor release claim and immutable fact,
  including safe exact reconciliation and settled replay; no extra
  request ledger. Current redacted bounded Sandbox snapshot response
  only. Original Agent/admission/queue, grant and history unchanged.
  No schema or driver recovery format change.

Validation: real stdio integration 3/3 (including approved attach,
replacement, final release, wrong/nested/duplicate-ID refusal, exact
terminal replay and original-ID interrupted attachment recovery after
Store reopen); existing offline Git lifecycle 1/1; headless protocol
8/8. All-feature/all-target strict CLI Clippy, durable library check,
minimal all-target check (two pre-existing dead-code warnings), full CLI
build, actual approval/Actor dependency and explicit recovery-only flag
smoke, scoped fmt/diff passed. Initial fixture retained an external
shared tool-router reference and prevented exclusive Store reopen; use
fresh tool options per test host, then restart passed. Strict Clippy
required boxing both cold approval variants; final grouped stdio run
passed. Unchanged Store/Host suites and pinned Nix/native-platform
qualification not rerun; existing durable-only binary blocker remains.
No physical containment promotion.

Next: exact live source-aware Actor/Turn admission through original
journal owners when available. Otherwise narrow actual host
`sandbox.create` production consumer or original independently
authorized native artifact/Process recovery proof acquisition.
The narrow Git attachment/replacement/release setter and offline
lifecycle are now actual host consumers; do not duplicate them or
enable recovery from untrusted request-selected paths. General mixed/
unversioned baselines, linked-checkout policy, bound-Agent structural
mutation, source-bearing Actor/Process admission and remaining
checkpoint/Sandbox host surfaces remain held.

## Previous local implementation delta — 2026-11-26: exact offline Git source release

Parent: `0110a2c09d5a4fcaaa1c8c2bc8ded4acd8baf0be` (source
replacement), signature verified. Original Agent/Turn journal and resource
CLI owners remain occupied. Independent unused-Sandbox named release,
including final-source removal, L5 only; no runtime activation.

- Production workspace-feature `aw sandbox-source-release --state-dir
  <existing private Store> <approval.json> <canonical-Sandbox> <source-name>`
  consumes the existing structural release owner. Same original
  Sandbox/name/CAS revision identifies the operation; no invented
  invocation ID, extra receipt or ledger. Current Project writer and
  exclusive Store owner must observe an exact open unused isolated
  Sandbox; original Applied construction/attachment/replacement descriptor
  and complete retained set must remain available. Existing source
  mutation barrier claims the full old set before the driver effect;
  exact layout/source and writer observations revalidated through commit.
  Same original release claim may reconcile after interruption; no
  general retry or source adoption. Failed effects or failed final
  publication retain the old binding set/revision and Unknown hazard.
  No separate recover flag: re-submit the exact original approved
  removal; original coordinator/driver distinguishes first claim and
  exact reconciliation. Changed, ambiguous or shared materialization
  stays held; no force delete, prune, broad backing GC or arbitrary
  physical locator. Final release proves named parent empty, retains
  it and exact layout identity, and removes just the binding at one
  Sandbox revision advance. No Agent creation/activation.
- Share existing offline closed-Sandbox maintenance private approval:
  v1 `{version,store_directory,store_id,store_generation,manager,sandbox,
  sandbox_rev,destination_root,destination_identity,repositories,source}`.
  Named removal requires `source` exactly equal to the command source
  name; closed retention requires absent/null source, never consumes
  named-removal approval. Exact canonical target and OS manager,
  current Store scope, full original named source locations and actual
  registered Git driver. Reuse the existing lease-backed pinned named
  layout and independent host exclusion of all users/writers, backing/
  retention users, aliases, mounts, other Stores through operation and
  interruption. Only ordinary private origin checkouts and existing
  private named-child layouts with cwd=tool_root; all siblings' exact
  identity verified without discarding their edits. No implicit
  disclosure, capture/restore, retention or execution grant.
- `SessionStore::sandbox_replay_source_release` returns None for the
  original current CAS (normal admission avoids history lookup).
  For a later revision, current Project View and exact canonical
  Sandbox required; the existing entity-indexed commit history must
  contain the exact original local `sandbox.sources.changed` release
  fact (`sbx-release:` identity, selected source_name, expected_rev+1,
  released=true). Metadata-only changes, replacement provenance,
  later names/revisions, or missing source alone cannot acknowledge
  release. Successful replay returns current redacted snapshot, before
  selecting the Git driver or probing the physical layout. It still
  requires the independent original semantic approval and current Store
  scope. A subsequent attachment at the same name is never touched.
  Original strict-CAS SDK release remains compatible; no schema,
  provenance index, operation ledger, recovery format or new resource
  owner. New command only invokes original Host and Store owners.

Validation (L5, Rust 1.95.0): production all-feature binary type-check;
grouped real offline Git/SQLite lifecycle 1/1 (81.56s), Store Sandbox
owner 4/4, Host source-checkpoint lifecycle 1/1 (167.01s). Existing
grouped fixture proves separate named/closed cleanup approvals, wrong
original origin and foreign layout refusal, modified worktree preserved
under unresolved release, exact repair/restart reconciliation, final
empty parent preserved, one revision advance, wrong name/revision and
replacement-fact replay refusal, exact replay after same-name
reattachment without touching the new materialization, and terminal
replay without installed Git or physical origins. Original retention
refs, other Sandbox content, Agent and public checkpoint lists preserved.
Existing Host multi-source interrupted physical removal, sibling
preservation and exact release-fact replay passed. Strict affected
all-feature/all-target Clippy, durable library/minimal all-target checks,
full binary build, actual source-release/retention help and required
args/unsupported continuation smoke passed. Scoped fmt/diff and signed
exact commit checked. Prior durable-only non-workspace binary blocker,
feature-specific warnings and broad CLI inventory discrepancy remain;
unchanged Process suites and pinned Nix/native-platform qualification
not rerun. Only isolated fixture effects; no real user source mutation.

Next: exact source-aware Actor/Turn admission through original journal
owners when available. All narrow offline standalone Git creation/
derive, unused-Sandbox attach/replace/continue/release and closed
retention consumers are now landed. Do not proliferate alternative offline
commands. If original journal ownership remains blocked, prioritize
remaining genuine production authority/containment or other sealed
Phase 3 owner boundaries. Broader mixed/unversioned assets, linked
checkout policy, task-bearing/cross-Project effects, protected host
RPCs, bound-Agent structural mutation and source-bearing Actor/Process
admission remain held.

## Previous local implementation delta — 2026-11-26: exact offline Git source replacement

Parent: `6974a4b35ad5281326eb1237bb846c0c7ce74029` (source
attachment), signature verified. Original Agent/Turn journal and
resource CLI owners remain occupied; independent unused-Sandbox
replacement consumer, L5 only. No source-bearing runtime activation.

- Production workspace-feature `aw sandbox-source-replace --state-dir
  <existing private Store> <approval.json> <canonical-Sandbox> <request-id>`.
  Shares attachment's original Project SandboxSourceAttach Prepared/
  barrier/inspection/publication owner and existing replacement
  fingerprint (Sandbox, original expected rev, exact incoming anchor,
  separate replace domain). Stable namespace
  `cli:sandbox-source-replace:<request-id>`.
  Mutually exclusive `--agent-recover` (inspect only),
  `--agent-abandon` (reject only an intact exact original predecessor
  with no incoming registration), and `--agent-continue`
  (explicit driver-proven post-release continuation of the original
  operation). No fresh preparation or rematerialization in normal
  recovery. After a genuine post-release gap the old logical binding
  and original revision remain fenced; only exact continuation may
  repair the gap, never abandonment of that old row. Fresh retries
  of unresolved/Rejected claims refuse. Terminal Applied or Rejected
  replay requires original semantic approval, not physical layout
  or installed Git, and never touches later resources.
- Reuse attachment private v1 approval fields; replacement additionally
  **requires** `replaced_repository: GitSourceLocation` naming the
  selected incoming anchor's name but the exact original origin, and
  optionally `allow_continuation: true` (default false). The final
  `repositories` set contains all unchanged sibling origins plus
  incoming origin. The old origin decision is explicit disposal
  permission, not inferred from a binding or incoming anchor. The
  original host authenticates current OS manager, exclusive Store
  generation, Project writer, exact open unused Sandbox revision and
  complete protected named-child layout. Current independent authority
  must cover both origins, retained versions, administration,
  materializations and other backing dependencies; all existing
  ordinary private-checkout/disjoint-layout/external-writer exclusions
  apply. Attachment rejects replacement-only approval fields (a null
  old origin and false continuation retain legacy semantics).
  `--agent-continue` requires a renewed approval explicitly enabling
  continuation; already Applied replay does not need this additional
  effect permission. No extra request scope or persistent continuation
  authority, no generic retry or prune. Replaced location is pinned
  in the same lease-backed `PinnedGitLayout` at the already selected
  destination and parent identity; the actual driver verifies original
  Applied descriptor and unchanged predecessor, incoming version,
  exact sibling identities and final predecessor release. No new
  retention acquisition, deletion of baseline refs, or inferred grant.
- `sandbox_recover_attachment_exact` shares the original receipt
  recovery before any reclaim; exact request checks revision, anchor
  and operation fingerprint. The existing exact inspection wrapper
  delegates to it. `continue_sandbox_replacement_exact` shares
  the existing driver proof/continuation, rejects attach mode before
  reclaim and holds the actual renewed fence through revalidation,
  driver effect/inspection, final publication or Unknown. Untouched
  predecessor, modified or ambiguous incoming, unaccounted backing,
  changed descriptor or missing independent authority refuses. Actual
  driver reuses original candidate and existing exact partial cleanup;
  completed incoming is preserved. Successful publication advances
  the original Sandbox and selected binding once, preserves siblings
  and layout, and records existing release provenance. No new schema,
  driver recovery format, receipt, Agent, checkpoint, grant, tool,
  resource owner or RPC.

Validation (L5, Rust 1.95.0): production all-feature binary type-check;
grouped real offline Git/SQLite lifecycle 1/1 (79.81s), Store Sandbox
owner 4/4, Host source-checkpoint lifecycle 1/1 (197.79s). Existing
grouped fixture proves real independent different-backing replacement,
modified predecessor and wrong old-origin refusal, attach/replace
approval separation, untouched original candidate continuation refusal
and exact abandonment, fresh replacement with one revision advance,
post-release gap preserves original logical binding/revision and rejects
inspect-only recovery/abandonment, default-deny continuation, changed
request refusal before reclaim, explicit renewed continuation after
restart, terminal replay without Git/physical origins and old Rejected
replay after later publication. Original and incoming retained refs,
original HEAD/index/content, layout, Agent and public checkpoint lists
preserved. Existing Host multi-source/partial replacement recovery
regression passed. Strict affected all-feature/all-target Clippy,
durable library/minimal all-target checks, full binary build, actual
replacement and attachment help, required args, continuation conflict
and attach continuation rejection smoke passed. Scoped fmt/diff and
signed exact commit checked. Prior durable-only non-workspace binary
blocker, feature-specific warnings and broad CLI inventory discrepancy
remain; unchanged Process suites and pinned Nix/native-platform
qualification not rerun. Only isolated fixture effects; no real user
source mutation.

Next: exact source-aware Actor/Turn admission when original journal
owners are available. Otherwise production exact source release
(including final-source removal) using the original release claim
and factual provenance, including replay after settlement without
physical reinspection. Standalone creation/derive, attachment and
replacement are now actual offline consumers; do not repeat them.
Broader linked checkout policy, mixed providers, ephemeral assets,
bound-Agent structural mutation, source-bearing Actor/Process
admission and Sandbox host RPCs remain held.

## Previous local implementation delta — 2026-11-26: exact offline Git source attachment

Parent: `8532f5e12a02477e22c4cb9ab5938c076935d39a` (standalone
retained-version Sandbox baseline), signature verified. Original Agent/
Turn journal and resource CLI owners remain occupied. Independent
unused-Sandbox attachment consumer, L5 only; no Agent/runtime activation.

- Production workspace-feature `aw sandbox-source-attach --state-dir
  <existing private Store> <approval.json> <canonical-Sandbox> <request-id>`
  uses the original SandboxSourceAttach Project receipt and existing
  named-source publication. Mutually exclusive `--agent-recover`
  (inspect/publish original effects) and `--agent-abandon` (reconcile
  only the original unpublished incoming worktree). Namespace
  `cli:sandbox-source-attach:<request-id>`. No replacement or removal
  is admitted by this command; occupied name refuses.
  Unlike standalone create/derive, the original attachment fingerprint
  includes exact incoming anchor and expected Sandbox revision, so
  terminal replay still requires the independent private approval
  containing those semantic inputs. Applied replay returns the current
  redacted Sandbox snapshot, no driver/layout access. Rejected replay
  verifies the original indexed Prepared/current Rejected fact, not a
  later current layout; a later successful attachment may legitimately
  advance the old Sandbox revision. No cleanup can target that later
  source. Fresh unresolved/Rejected retry and Applied abandonment refuse.
- Private v1 JSON:
  `{version,store_directory,store_id,store_generation,manager,sandbox,
  sandbox_rev,anchor,destination_root,destination_identity,repositories}`.
  Manager authenticated local OS principal, active exclusive Store scope,
  original current Project writer, exact open unused Sandbox/rev
  required. `anchor` is exact existing SourceAnchor for a retained
  required Git version; no newly acquired retention, branch/HEAD
  selection or implicit source permission. `repositories` covers
  complete sorted final named layout (all old origins and incoming
  origin); exact original Applied descriptors and retained siblings
  verified by Git host. Shared private approval lease and pinned Git
  layout: cwd=tool_root=destination_root, ordinary private origin
  checkouts, disjoint existing private named-child layout. Fresh
  incoming target must be absent, foreign files/links refused; recovery
  uses original descriptors, not new path discovery. Only unused
  Sandboxes, including the empty first-source layout or originally
  managed siblings, qualify. Original Store rejects bound/shared/
  active/unresolved layouts and preserves first-source layout
  reservation plus source barrier. Independent host excludes all
  outside users/writers, aliases, mounts, other Stores, backing and
  retention users through operation and interruption; no physical
  containment claim. Approval is separate from any native execution,
  checkpoint history, retention cleanup or metadata grant.
- Reusable `SandboxMaterializationRequest {expected_rev,anchor,replace}`
  checks original semantic fingerprint before recovery reclaim;
  `sandbox_inspect_attachment_exact` and
  `sandbox_abandon_attachment_exact` share existing original receipt
  and barrier owner. Exact Rejected replay checks immutable indexed
  claim; the original transactional Rejected fact is authoritative
  even after unrelated later revisions. Existing SDK methods remain
  available. Shared Git attachment inspection/abandonment now retain
  the actual independently authorized physical guard outside the
  inspector/reconciler callback through Unknown settlement on error
  as well as successful publication/cleanup (including existing SDK
  replacement). No reexecution, adoption of a new candidate or
  physical cleanup of any Applied resource. First attachment increments
  original Sandbox rev and binding rev once, retains exact layout,
  other binding identities and source retention. No new schema,
  receipt, resource owner, Agent, checkpoint, grant, model tool or RPC.

Validation (L5, Rust 1.95.0): production all-feature binary type-check;
grouped real offline Git/SQLite lifecycle 1/1 (57.11s), Store Sandbox
owner 4/4, Host source-checkpoint lifecycle 1/1 (164.82s). Existing
grouped fixture proves exact first-source attachment, stale revision/
busy approval/foreign destination refusal, bound-Sandbox refusal before
planning, original unresolved layout reservation, edited unpublished
candidate preserved through failed cleanup, exact repair/restart
abandonment, subsequent fresh attach and old Rejected replay without
touching the new binding, changed anchor/revision/replacement request
refusal before inspection, original interrupted candidate publication
after restart, terminal replay with original approval but no Git or
physical origin. Parent content/HEAD/index, retained refs, Agent and
public checkpoint lists unchanged. Existing Host multi-source,
replacement and partial cleanup regression passed. Strict affected
all-feature/all-target Clippy, durable library/minimal all-target
checks, full binary build, actual CLI help/required args and mutually
exclusive mode smoke passed. Scoped fmt/diff and signed exact commit
checked. Prior durable-only non-workspace binary blocker, feature-specific
warnings and broad CLI inventory discrepancy remain; unchanged Process
suites and pinned Nix/native-platform qualification not rerun. Only
isolated fixture effects; no real user source mutation.

Next: exact source-aware Actor/Turn admission when original journal
owners are available. Otherwise production unused-Sandbox replacement
(including separately authorized post-release-gap continuation and
original old+incoming origin fences), or exact final-source release
through original release claim and factual event. Attachment is
now a real offline consumer; do not duplicate it. Broader linked
checkouts, mixed providers, ephemeral assets, bound-Agent structural
mutation, Sandbox host RPCs and source-bearing Actor/Process admission
remain held.

## Previous local implementation delta — 2026-11-26: offline retained-version Project Sandbox creation

Parent: `bab8987c86260e906a8266f5c4763c0615698a77` (standalone
Git derive), signature verified. Original Agent/Turn journal and resource
CLI owners remain occupied; independent versioned baseline consumer,
L5 only. No source-bearing runtime activation.

- Production workspace-feature `aw sandbox-create --state-dir <existing
  private Store> <approval.json> <canonical-Project> <request-id>`
  uses the original Project-scoped SandboxCreate Prepared/inspection/
  publication owner, with from=None. Explicit mutually exclusive
  `--agent-recover` inspects/publishes original effects and
  `--agent-abandon` reconciles only unpublished original materializations.
  Stable namespace `cli:sandbox-create:<request-id>`. Applied replay
  returns the original current redacted Sandbox before config/driver
  selection; Rejected abandonment verifies original claim/candidate
  absence. Fresh unresolved/Rejected retry, Applied abandonment,
  substituted Project/request and absent original recovery refuse.
  Neither host-selected layout nor baseline is a public request selector.
- Strict private approval JSON v1:
  `{version,store_directory,store_id,store_generation,manager,project,
  baseline,binding,destination_identity,repositories}`.
  Manager is authenticated OS principal; current Project writer and
  active exclusive Store scope required. `baseline` is a canonical
  `SourceSet {coverage:"selected", anchors:[SourceAnchor...]}`
  selecting nonempty complete required retained Git versions, not
  mutable HEAD, branch names or unversioned/ephemeral assets. Each
  anchor is the existing typed driver/schema/name/source_ref/access/
  checkpoint_policy/identity/retention/fields descriptor, checked by
  GitSourceAnchor conversion and actual driver retention/content
  verification. The original host independently approves exact metadata,
  backing objects, retention and materialization for this destination
  Project; no history grant or existing checkpoint ID confers this
  authority. Retained versions may be independently selected from
  existing retention, but no new retention acquisition/ownership is
  fabricated. Binding has cwd=tool_root; ordinary private origin
  checkouts and existing disjoint private named-child destination only.
  Same bounded config lease, pins and exact destination identity; host
  excludes all other writers/users, aliases, mounts, other Stores and
  retention users through execution, inspection, publication and
  interruption. No global physical containment or autonomous policy.
- `SandboxRecoverySelection::{Baseline(&SourceSet),Parent{reference,rev}}`
  shares exact baseline/parent + layout check in original Store recovery
  before claiming the original barrier or running driver inspection.
  Original exact derive SDK wrappers delegate; generic SDK APIs remain
  compatible. Baseline anchors sorted by name at approval loading as
  at original preparation; compare complete original set including
  immutable retention identity, access/policy/schema/fields. Same
  `resume_sandbox_create_exact` and
  `abandon_sandbox_create_exact` Git host paths, holding approval
  through failed inspection/Unknown as well as final publication or
  cleanup. No additional receipt format or recovery ledger. Baseline
  abandonment does not release the independently retained anchor.
- Consolidate duplicate offline Git layout guard structs into one
  `PinnedGitLayout` borrowing the original file lease and owning the
  actual directory pins, with shared destination lexical preflight.
  Existing checkpoint restore, Sandbox derive and closed-Sandbox
  retention use the same guard. No new physical authority from this
  refactor. Original Prepared, source barrier and Git materialization
  ownership unchanged. No new Agent, history, checkpoint, grant, model
  tool, RPC or schema.

Validation (L5, Rust 1.95.0): production all-feature binary type-check;
grouped real offline Git/SQLite lifecycle 1/1 (46.89s), Store Sandbox
owner 4/4, Host source-checkpoint lifecycle 1/1 (160.41s). Existing
grouped fixture proves missing/mismatched retained version refusal,
held approval refusal, exact fresh baseline despite changed mutable
origin, Applied replay, changed original baseline/layout recovery
refusal before inspector, original child publication after restart,
exact unpublished abandonment/rejection and no retry, unchanged
baseline retention refs/parent/Agent/checkpoint lists and original
HEAD/index/content, terminal replay without config/driver/repo.
Existing Host multi-source construction and partial cleanup passed.
Strict all-feature/all-target Store/Host/CLI Clippy, durable library
and minimal all-target checks, full binary build, actual help/required
args and mode-conflict smoke plus derive help, scoped fmt/diff passed.
Prior durable-only non-workspace binary blocker, feature-specific
warnings and broad CLI inventory discrepancy remain; unchanged Process
suites and pinned Nix/native-platform qualification not rerun.
Only isolated fixture effects; no real user Sandbox creation or cleanup.

Next: exact live source-aware Actor/Turn admission when original journal
owners are available. Otherwise independent unused-Sandbox attachment/
replacement and final-source release with original Prepared descriptors
and current exact layout authorization. Standalone retained-version
creation and mutable parent derivation are now actual offline consumers;
do not duplicate them. Empty/unversioned/mixed baseline effects, linked
checkout policy, Sandbox host RPCs, bound-Agent structural mutation
and source-bearing Process/Actor admission remain held.

## Previous local implementation delta — 2026-11-26: exact offline standalone Git Sandbox derivation

Parent: `8e0c950332afd210ffe9cfe7b5ee7c656f9737b7` (source identity
metadata), signature verified. Original Agent/Turn journal and resource
CLI owners remain occupied. Independent standalone Sandbox constructor
consumer, L5 only; no source-bearing runtime activation.

- New workspace-feature offline `aw sandbox-derive --state-dir <existing
  private Store> <approval.json> <canonical-parent-Sandbox> <request-id>`.
  `--agent-recover` inspects/publishes the original candidate;
  `--agent-abandon` reconciles only unpublished effects. Modes are
  mutually exclusive. Parent supplies exact canonical Project; no redirect.
  Stable invocation namespace `cli:sandbox-derive:<request-id>` uses
  original SandboxCreate fingerprint (Project/from/request), no second
  constructor, ledger, receipt or candidate. Layout and parent revision
  are independently selected host inputs, not client request parameters.
  Applied replay before approval/driver selection returns the original
  current redacted Sandbox snapshot. Rejected cleanup replay verifies
  original source claim and candidate absence, without config/driver.
  Fresh retry of unresolved/Rejected, and abandonment of Applied, refused.
- Private v1 JSON: `{version,store_directory,store_id,store_generation,
  manager,parent,parent_rev,binding,destination_identity,repositories}`.
  Manager is authenticated local OS principal; original Project writer,
  exclusive Store owner and exact Store scope required. `binding` is
  existing SessionBinding (only cwd/tool_root are Sandbox layout facts),
  cwd=tool_root; destination identity is [volume,object]. Each repository
  is existing GitSourceLocation {name,repository,repository_identity}.
  Exact current open parent revision pins complete observed required
  bindings, sorted exact names and actual registered Git implementation.
  First CLI cut admits only ordinary private origin checkouts at parent
  root (one source) or named children, and fresh existing private
  destination parent with named child targets. Parent cwd=tool_root;
  layouts and approval/Store directories disjoint. Reuse bounded private
  approval lease, ordinary checkout and named-layout pins; reject
  unrelated files and mismatched origins/identity. Host must independently
  exclude all other users/writers, mounts, aliases, Git backing/retention
  users, Store and approval access through operation and interruption.
  Advisory leases/observations do not establish physical containment.
  Linked parent worktrees and other layouts remain outside this CLI cut.
- Original Store `sandbox_prepare_derive_exact` checks approved parent
  revision in the initial transaction before the planner; original
  immutable parent observation and layout/writer fences are rechecked
  before Prepared and publication. Exact inspection/abandonment check
  original stored parent revision and Sandbox layout digest before
  reclaiming the original all-source claim. The same original
  SandboxCreateBoundary, candidate, descriptors, source mutation barrier,
  inspection, held publication and cleanup owners remain. Host shares
  the existing derive/capture+restore implementation; recovery holds
  independent approval through failed inspection/Unknown as well as
  success. No reexecution in recovery, no public checkpoint, Agent,
  queue or grant creation. Derived child uses original private retention
  and materialization ownership. Parent content/HEAD/index unchanged.
  Ambiguous/modified worktree or uncertain scratch remains held.
- No new schema, driver recovery format, Sandbox namespace, metadata
  disclosure, RPC method, model tool or execution authority. Existing
  generic trusted SDK construction and cleanup methods remain available
  through the same owner. Exact terminal cleanup additionally checks
  the original reconciled claim rather than trusting a Rejected enum.

Validation (L5, Rust 1.95.0): production all-feature binary type-check;
grouped real offline Git/SQLite lifecycle 1/1 (46.99s), Store Sandbox
owner 4/4, Host source-checkpoint lifecycle 1/1 (164.74s). Existing
grouped fixture proves stale parent rejection before planning, held
approval lease/foreign destination refusal, real isolated dirty child,
Applied replay, exact wrong parent revision/layout recovery refusal
before inspection, original completed child publication after restart,
modified unpublished checkout preserved with hazard, exact repair and
restart cleanup, terminal rejection/no retry, published children intact,
unchanged parent/Agent/checkpoint lists and source HEAD/index/worktree,
terminal replay without config/driver/repo. Existing Host multi-source
and partial cleanup regression passed. Strict all-feature/all-target
Store/Host/CLI Clippy, durable library/minimal all-target checks, full
binary build, actual help/required args and mutually exclusive mode
smoke, scoped fmt/diff passed. Prior durable-only non-workspace binary
blocker, feature-specific warnings and broad CLI inventory discrepancy
remain; unchanged Process suites and pinned Nix/native-platform
qualification not rerun. Only isolated fixture effects; no real user
Sandbox creation/cleanup or publication.

Next: exact live source-aware Actor/Turn admission if the original journal
owners are free. Otherwise independent standalone versioned baseline
construction or original unused-Sandbox source attachment/replacement
under exact approval and Prepared custody; never bypass bound-Agent
quiescence or original effects. Do not repeat standalone derivation,
offline checkpoint/retention or metadata wiring. Broader linked-layout,
ephemeral/mixed baselines, original Sandbox host RPCs and source-bearing
runtime/Process containment remain held.

## Previous local implementation delta — 2026-11-25: independent source identity metadata disclosure

Parent: `bcd18323c83f33a7d609d5d11273f1031bc64216` (Vault entry metadata),
signature verified. Original Agent/Turn journal and resource CLI owners
still occupied; independent source metadata consumer, L5 only.

- Close the protected identity portion of SPEC §§18.5 and 25.4 on
  existing local stdio `sandbox_get`, `sandbox_sources_list`,
  `checkpoint_get`, `checkpoint_list`. No new RPC method/selector,
  model tool, source execution, driver call, grant, schema or resource
  owner. `sandbox_list` remains its compact redacted summary page.
  Default unconfigured responses remain unchanged; other resources/
  named sources stay redacted. No extension Views or provider-specific
  recovery fields disclosed.
- Explicit local startup `--agent-source-metadata-approval <file>`
  requires the original exact SQLite Actor-owner/stdio/tools-off binding.
  Private bounded JSON v1: `{version:1,store_directory,policy:{store_id,
  store_generation,actor,actor_user_id,project,sources:[...]}}`.
  Each selection is either
  `{kind:"binding",sandbox,sandbox_rev,binding_rev,source:{name,driver,
  schema,source_ref}}` or `{kind:"anchor",checkpoint,source:{name,
  driver,schema,source_ref,version}}`. The `version` is the exact
  immutable SourceAnchor.identity, not a locator or caller assertion
  of availability. Store generation is the original restore generation,
  actor_user_id the original stable user. No wildcard, duplicate,
  arbitrary provider fields, materialization/retention paths, or
  new grant. Selection count bounded by existing hard source limit,
  file 1 MiB. Host independently approves these exact metadata identities
  for this subject/current Project, not merely because it can manage
  a Sandbox or read history. Policy stays outside Store and execution
  layout; host excludes other access, aliases, ancestor and external
  writers. Existing private approval loader/lease extracted from Git
  maintenance and reused, no second file-policy mechanism. File is
  reread under its actual exclusive advisory lease per disclosure read
  and held through complete Store snapshot, JSON projection and size
  check. Cooperating policy writers honor same inode lease; no replacement
  while leased. Policy edits/empty selection govern future reads without
  a Store write. Invalid/missing/busy/stale-scope configured approval
  fails closed; no previously approved metadata cached or replayed.
- Reusable Store `SourceMetadataApproval` validates the exact typed
  selection and bounded scope; `SourceMetadataView<T>` is deliberately
  nonserializable and returns the original snapshot plus exact approved
  identities. The Store checks current Project View or original
  checkpoint source Agent View, stable principal/user and Store scope
  inside the same read transaction; checkpoint pagination/cursor
  semantics remain unchanged. Binding match includes exact open
  Sandbox and binding revision, name/driver/schema/source identity;
  anchor match includes live checkpoint identity and exact immutable
  version. No extra provider lookup, no backing availability assertion.
  Host output adds optional `source` (typed name/driver/schema/source_ref
  and anchor version only) to the matching redacted source summary.
  Closed Sandbox/retired checkpoints do not disclose retained private
  custody. Reads remain meaningful with an unavailable driver/repository
  when the independent metadata decision still covers the immutable
  identity. No SourceRef use/materialize permission, raw locators or
  secret bytes returned. No retroactive recall of prior disclosure.

Validation (L5, Rust 1.95.0): grouped real Git/SQLite offline
checkpoint/Sandbox lifecycle 1/1, actual configured stdio tests 2/2,
Store checkpoint 4/4, Store Sandbox 4/4. Exact binding/version projection,
default and stale-selection redaction, wrong stable-user scope denial,
policy lease contention, no inherited checkpoint permission, explicit
additional checkpoint selection and retired-anchor redaction, live
immutable anchor disclosure after the driver/repository disappear,
policy withdrawal and unchanged source grants/Agent revision are covered
in existing grouped fixtures. Actual bound Host accepts explicit policy
selection and refuses duplicate activation. Initial compile caught
SourceName's intentionally unordered type as a BTreeMap key; corrected
to existing name strings without changing core type semantics.
Strict all-feature/all-target Store/Host/CLI Clippy, durable library
and minimal all-target checks, full binary build, actual startup
dependency smoke and scoped fmt/diff passed. Previous durable-only
non-workspace binary blocker, feature-specific warnings and broad
CLI inventory discrepancy remain. Unchanged Host physical/Process
suites and pinned Nix/native-platform qualification not rerun.
Only isolated fixture identities disclosed; no real user source
disclosure, mutation or publication.

Next: exact live source-aware Actor/Turn admission through original
journal owners when available. Otherwise take another substantial
independent boundary (actual physical recovery/containment or original
Sandbox construction/attachment host composition). Both Vault and
source identity metadata now have actual independent host consumers;
do not repeat metadata or offline lifecycle wiring. Remaining
provider-specific extension Views and broader metadata authority,
production Process projection/containment and source-bearing admission
remain held. Prior L5 strict Linux containment restriction unchanged.

## Previous local implementation delta — 2026-11-25: exact provider-authorized Vault entry metadata

Parent: `7f9a2f6116ef3eb0472412ad7e648c3b8d1fad69` (live signing broker),
signature verified. Original Agent/Turn journal and resource CLI owners
still occupied; independent protected Vault metadata consumer, L5 only.

- Production Process dispatch was not promoted: existing source Process
  consumes original journaled ToolStarted and source custody; no live
  source-aware Actor admission without the original journal owners. Actual
  L5 execution environment has cgroup v2 mounted read-only, no effective
  capabilities, NoNewPrivs=1; no independently qualified closed-descendant
  Linux scope. Existing direct Unix scope remains best-effort; strict
  containment continues to refuse. Frozen dotlink Sandbox is untouched.
- Close the corresponding VaultProvider metadata portion of SPEC §28.10
  on the existing authenticated `agent_vault_list` stdio surface. No new
  RPC method, selector, capability registry or flag. Existing configured
  signing.json v1 entry gains optional boolean `disclose_entry_ref`
  (default false; managed provisioning also defaults false). This is a
  separate provider-owned disclosure decision for that entry's configured
  exact manager, not inferred from the attach/use grant or broker startup
  capability. Existing configs and unapproved entries retain the original
  redacted output. The existing explicit local provider activation grants
  redacted binding metadata for its exact current Agent; the provider
  must independently approve each additional entry reference.
- Reuse the original bounded Store list, exact canonical Agent and current
  Manage check, same SQLite snapshot, actor/Store scope and access-generation
  revalidation. `VaultGrantView` contains the original flattened summary
  plus optional typed `entry: VaultEntryRef` (provider ID and opaque entry
  ID), omitted when unauthorized. `agent_vault_list_signing_metadata`
  obtains the real registered provider, holds its read guard through the
  Store snapshot and projection, and matches exact live policy, manager
  principal AND stable user, current grant, lifecycle and supported
  projection. Revoked/rotated, stale ACL, wrong manager/provider and
  old-provider-after-restart grants stay redacted; no key read or entry
  enumeration. Base summary's revalidation_required still describes the
  Store observation, not live provider-use authority. Reattach is still
  an explicit independent mutation. No scopes, authority/secret/backend
  locators, key bytes, history/ACL inheritance, or new persistence.
  Redacted generic SDK `agent_vault_list` remains compatible.
- Metadata disclosure does not authorize execution, and the host's provider
  configuration exclusion contract still applies. Changing configuration
  requires the existing live withdrawal and explicit activation; already
  disclosed metadata cannot be recalled.

Validation (L5, Rust 1.95.0): Store Vault signing 2/2 and actual
configured Host/stdio Vault lifecycle 1/1. Existing grouped fixtures
prove default-redacted legacy config, opt-in exact typed entry projection,
separate host metadata denial, ACL broadening/regrant and Manage-only
peer redaction, provider withdrawal, restart without regrant, and
current exact reattachment; no protected scope/key/authority locator or
revision fanout. Initial fixture moved a borrowed provider key; corrected
with a clone. Strict Store/CLI all-feature/all-target Clippy, durable
library and minimal all-target checks, full binary build, real CLI help
and scoped fmt/diff passed. Unchanged Process and headless suites not
rerun this slice. Prior durable-only non-workspace binary field blocker,
feature-specific warnings and broad inventory discrepancy remain;
pinned Nix/native-platform qualification not rerun. Only private test
provider entries used; no real user Vault disclosure or publication.

Next: exact live source-aware Actor/Turn admission if the original journal
owners are free. Otherwise protected SourceBinding/checkpoint anchor
metadata under an independent exact disclosure decision, remaining
physical recovery or actual Process projection/containment only when
its authority can be established. The configured signing broker and
provider-authorized Vault binding metadata are now actual consumers;
do not repeat their wiring or enable unsupported Process execution.
Socket/file/env production dispatch remains held.

## Previous local implementation delta — 2026-11-25: explicitly selected live signing broker

Parent: `29e4d4d9c60ac8d762607305a68f5968d62b3e4e` (closed Git Sandbox
retention), signature verified. Original Agent/Turn journal and resource CLI
owners still occupied; independent provider-specific broker consumer, L5 only.

- The already configured signing Vault now has a real synchronous production
  broker consumer for the authenticated local stdio Actor host. Explicit
  startup selection `--agent-signing-broker-entry <entry>` requires the
  existing `--agent-signing-vault-root`, exact SQLite Session/Actor-owner
  and tools-off constraints. The Vault binding/metadata port alone does
  not enable the service. No new provider, key configuration, model tool,
  generic Vault invoke, remote transport or Agent activation.
- The reusable `aw_store::SigningBroker<S>` pins the exact selected provider
  registration and policy identity (entry, name, scope, actor, Agent,
  authority generation, Store scope) and owning writer epoch. The cloned
  registry is the same original owner; each synchronous operation creates
  its own non-Sync reader, without an extra registry or mutex. Selection
  checks the actual configured provider, exact actor/Agent, open admission,
  Submit, Store scope, local Session owner/writer epoch and current key
  version, but issues no grant. Every operation reacquires the actual
  provider guard, rejects any different decision, and calls the existing
  shared HMAC broker with the same immediate Store transaction fencing
  Agent admission, current exact grant revision/access generation, actor,
  Store scope and original writer epoch through key use and settlement.
  The original generic SDK method still delegates to that same operation
  with its existing current-writer semantics. Replacement of the selected
  provider policy requires explicit reselection, not just attaching a new
  grant. Provider restart invalidates prior grants; no automatic regrant.
- The stdio hello advertises `signing_broker_sign` only when explicitly
  selected. After the original request ID/budget and strict parameter gate,
  the service accepts only `{grant_rev, message}` (positive exact revision,
  1..65536 bytes of non-NUL UTF-8 text) and returns `{"tag":"<64 lowercase
  hex characters>"}`. The bound host rechecks its original Actor state
  and Agent binding before invoking the selected broker; scope, entry,
  key/provider identity, target, paths and projection cannot be supplied
  by the client. No key bytes, protected locators, generic decrypt or
  arbitrary output destination. HMAC encoding is unchanged:
  `aw-vault-signing-broker-v1\0 || len(scope)_BE64 || scope ||
  len(message)_BE64 || message`. This is a pure synchronous computation,
  not a durable external mutation, so no new receipt/replay owner. Same
  connection duplicate IDs remain rejected; a fresh request revalidates
  live authority every time, including after loss. The host independently
  authorizes disclosure of the derived tag to its local stdio consumer;
  relying-service freshness/replay and post-disclosure revocation remain
  outside this cut.
- No source-bearing Actor or Process admission change, additional
  schema, credential inheritance or model registry expansion. The original
  configured provider root and ancestor/alias/writer exclusion contract
  still applies. The source Process proof projection remains a lower host
  primitive; no claim that a source-bearing runtime now dispatches it.

Validation (L5, Rust 1.95.0): configured real local Host/stdio Vault
broker lifecycle 1/1, Store Vault signing 2/2, headless protocol 8/8,
Host source-Process 2/2. The existing grouped fixture now exercises the
actual opt-in broker and verifies no implicit grant, wrong selected entry
and writer epoch refusal, exact HMAC equality with the original SDK,
strict client params/size, duplicate IDs, held admission, withdrawal,
fresh provider restart requiring regrant, removal, and no Agent revision/
queue/model tool changes from signing. Strict all-feature/all-target
Store/Host/CLI Clippy, durable lib, minimal all-target checks, full CLI
build, actual broker startup flag dependency smoke and scoped fmt/diff
passed. Initial compile rejected retaining the non-Sync registry reader;
corrected to share the registry owner and acquire a reader per call.
Corrected fixture admission argument order and feature-specific trait
import. Additional durable-only all-target check exposed an existing
non-workspace `src/subagents.rs:2744` reference to absent
`Inner.state_dir` (same source on parent; parent build not rerun);
this independent owner was not modified. Durable library/minimal/full
supported gates passed; durable-only binary gate remains unqualified.
Existing feature-specific warnings remain. Pinned Nix/native-platform
qualification and broad CLI inventory discrepancy not rerun. No real
user key or provider service invoked; only fixture-owned keys used.

Next: exact live source-aware Actor/Turn admission if original journal
owners are free. Otherwise prioritize independent production Process
projection authority/containment or protected source metadata. The narrow
configured signing broker is now reachable through the trusted local
stdio host; do not duplicate its dispatch or conflate it with model or
Process authority. Socket/file projections, production Env/Process
dispatch, broader physical containment and remaining Phase-3 gates held.

## Previous local implementation delta — 2026-11-25: exact closed Git Sandbox retention reconciliation

Parent: `2291ac301201c00d09852ff3edf4637cfdcb8eff` (offline original
capture/restore abandonment), signature verified. Original Agent/Turn journal
and resource CLI owners remain occupied; independent closed-Sandbox physical
reconciliation slice, L5 only.

- Production workspace-feature command `aw sandbox-retention <approval.json>`
  operates only on an already-closed Sandbox with exact original managed
  Git materialization provenance. It never requests Agent or Sandbox closure,
  activates an Agent, discards queue custody, changes a live binding, releases
  checkpoint retention or prunes shared Git objects. Strict v1 private JSON
  fields: `version`, `store_directory`, `store_id`, `store_generation`,
  `manager`, `sandbox` (exact canonical ref), `sandbox_rev` (original
  closed revision), `destination_root`, `destination_identity:[volume,object]`,
  `repositories` (each `{name,repository,repository_identity:[volume,object]}`).
  Existing private Store owner, local OS principal and Project writer
  authority required. The first CLI cut accepts only a private named-child
  layout with cwd equal to tool_root, ordinary private origin checkouts,
  and independent approval of every retained source. It preserves the
  containing destination directory. Whole-root and other host layouts
  remain SDK-only or unsupported. Approval is distinct from native tool
  access, restore and retired-checkpoint permission.
- The original closed-source owner now exposes fenced read-only preflight
  before claiming cleanup. Recheck exact closed snapshot, retained set,
  quiescence, dependencies, registered binding schemas and current Project
  authority in the claim transaction. Denial before claim creates no new
  Unknown hazard. Existing generic trusted method delegates to the same
  owner, preserving its returned-guard semantics. Git host verifies original
  Applied per-binding descriptors, approved origins, exact named targets
  and whole layout before claim; actual conditional release uses the existing
  driver methods. Retain independent approval through failure and final
  settlement. Failed/partial physical release keeps the complete original
  closed set and reservation until exact reconciliation. No additional
  retention owner, schema, registry, receipt or event.
- Exact original closed revision is optional at the SDK boundary and
  mandatory in the CLI approval. Fresh cleanup advances revision once
  with the existing local sandbox.retention.released fact; terminal replay
  requires that fact at the immediately following revision. It skips
  Git lookup and physical layout inspection (the private approval and
  current Store/Project authority are still required). An arbitrary closed
  empty Sandbox or wrong revision is not a successful exact cleanup replay.
- Share canonical named-location validation and private named-layout pinning
  between restore and closed-Sandbox maintenance, reuse the bounded
  approval loader/lease, exact Store scope and private checkout observations.
  Independently exclude other layout/Git backing users, aliases, mounts,
  other Stores and external writers for the entire operation; neither
  advisory lease nor directory pins alone are physical isolation. Modified
  or unrelated files, missing/incompatible driver, unproved provenance,
  retained dependent children or ambiguous layout remain held.

Validation (L5, Rust 1.95.0): grouped real offline Git/SQLite
checkpoint/Sandbox lifecycle 1/1; Store checkpoint owner 4/4; Store
Sandbox owner 4/4; Host source-checkpoint lifecycle 1/1. The grouped
regression proves open/stale Sandbox refusal, foreign-file preservation
and no new preflight hazard, modified managed checkout retention and
Unknown custody, exact repair/restart release, preserved closed Agent
identity and unrelated live sibling/retention, and terminal replay after
the original layout and driver disappear. Strict all-feature/all-target
Store/Host/CLI Clippy, durable lib and minimal all-target checks, full
binary build, required-approval CLI smoke and scoped fmt/diff passed.
Existing feature-specific warnings remain. Unchanged Git/Process suites,
broad CLI inventory discrepancy and pinned Nix/native-platform
qualification were not rerun. Only private fixture layouts reconciled;
no real user cleanup or publication.

Next: exact live source-aware Actor/Turn admission through original
journal/queue/context owners if free. Otherwise proceed with independent
protected source metadata or Vault/Process dispatch authority. Exact closed
Sandbox managed Git maintenance is now an actual narrow host consumer;
broader Sandbox structure mutation/cleanup, physical containment and
source-bearing runtime admission remain held. Do not repeat offline
lifecycle wiring or weaken authority to finish Phase 3.

## Previous local implementation delta — 2026-11-25: exact offline capture/restore abandonment

Parent: `5cfc6f632dce2f41a365fd131eb1dfc98bb1f59f` (captured Git
restore), signature verified. Original Agent/Turn journal and resource CLI
owners remain occupied; independent original-custody cleanup slice, L5 only.

- Both workspace-feature offline commands `checkpoint-capture` and
  `checkpoint-restore` accept explicit `--agent-abandon`, mutually
  exclusive with `--agent-recover`. Supply the original request ID,
  semantic arguments and existing private approval. Cleanup authorization
  is separate from native tool access, capture/restore creation and logical
  checkpoint retirement. Successful reconciliation emits only
  `{"status":"rejected"}`. Never abandons an Applied checkpoint/Agent,
  creates a candidate, recaptures, rematerializes or broad-prunes Git.
- Capture uses the exact original request fingerprint before reclaiming
  existing custody, with the registered Git driver resolved lazily. Restore
  additionally checks the exact original SessionBinding digest and excludes
  independently selected baselines. Terminal Rejected replay checks the
  original receipt and candidate absence without reloading approval, driver
  or physical layout; request mismatch still fails. Restore's read-only
  replay lookup shares the original semantic/receipt validation, not a new
  ledger. Existing general trusted SDK cleanup methods remain compatible.
- The original source claim and all-source mutation barrier own cleanup.
  Check every original descriptor/location before Git release, then use the
  existing exact retention/scratch and worktree/partial-tree cleanup methods.
  Changed refs, modified/ambiguous worktrees and unproven scratch stay
  unresolved. Rejected and barrier settlement commit atomically only after
  every original resource is absent or released. The shared Store
  reconciliation keeps returned guards through final failure's Unknown
  settlement as well as success. Git capture, restore and standalone
  Sandbox cleanup hold the acquired physical fence outside the callback
  so it also survives provider error. No new schema, config format, driver
  descriptor or cleanup owner.
- The offline commands retain their existing narrow authority contract:
  exact current local manager/actor, private approval lease, original
  named roots and explicit operator Git administration/exclusion. Capture
  still requires a current matching configured native approval; restore
  remains same-Project/private/taskless with exact protected destination.
  The operator must have continuously protected original private candidate
  and scratch namespaces, Git backing and other retention users. Advisory
  leases and directory observations do not prove physical containment.
  Unmarked/ambiguous scratch or non-exact partial materializations remain
  held, as do cleanup under a changed capture binding and broader layouts.

Validation (L5, Rust 1.95.0): grouped real offline Git/SQLite
capture/restore/abandonment/retention lifecycle 1/1; Store checkpoint
owner 4/4; Host source-checkpoint lifecycle 1/1. Grouped regression
reuses the existing interruption fixtures and proves wrong original
request/layout refusal, changed retention/modified worktree preservation
and retained hazard, exact repair/restart reconciliation, absent private
candidates, Applied cleanup refusal, never-retry Rejected receipts,
terminal replay without config/driver, unchanged published resources
and source HEAD/index/worktree. Strict Store/Host/CLI all-target/all-feature
Clippy, durable lib and minimal all-target checks, full CLI binary build,
actual capture/restore help and conflicting recover/abandon rejection,
retention help and scoped fmt/diff passed. Existing feature-specific
warnings remain. Unchanged Git/Process suites, broad CLI inventory
discrepancy and pinned Nix/native-platform qualification not rerun.
Only isolated fixture effects reconciled; no real user cleanup or
publication.

Next: live source-aware Actor/Turn admission if original owners are free;
otherwise independent protected metadata or Vault/Process authority,
or exact closed Sandbox/materialization maintenance. Offline capture,
restore, original abandonment and retired checkpoint retention now have
actual narrow host consumers. General physical/provider exclusion and
remaining authority/activation gates remain held; do not repeat offline
lifecycle wiring or weaken admission to finish Phase 3.

## Previous local implementation delta — 2026-11-25: independently approved captured Git restore and exact recovery

Parent: `c99ff5478d657a56f61cebe50fdef01dfff90ac7` (configured offline
Git checkpoint capture), signature verified. Original Agent/Turn journal
and resource CLI owners remain occupied; independent offline restore slice,
L5 only.

- Production workspace-feature `aw checkpoint-restore --state-dir <state>
  <approval.json> <checkpoint> <request-id>` with optional `--session-title`
  and `--agent-recover`. Taskless, same source Project, private history access,
  explicit local OS principal, existing exclusive Store owner. Uses original
  captured-source Git Prepared/execute/inspect/publish and original history,
  fresh Sandbox and Agent owners. Destination Agent remains held; no task,
  activation, inherited grant or credentials, or inferred destination profile.
- The restore approval is a separate independent physical/administrative
  decision, not native filesystem access or retained-source cleanup authority.
  Strict v1 private JSON (max 1 MiB) fields: `version`, `store_directory`,
  `store_id`, `store_generation`, `manager`, `checkpoint`, `binding` (the
  existing full non-secret SessionBinding, explicitly supplied by the host),
  `destination_identity:[volume,object]`, `repositories` (each `{name,
  repository,repository_identity:[volume,object]}`). The binding's tool_root
  and working_directory must equal the exact existing canonical private
  destination parent, disjoint from approval/Store/origin state. Every
  captured named Git anchor must match the exact selected repository and
  checkpoint; targets are direct children named by the SourceName, never
  arbitrary caller/descriptor locators. Fresh parent must be empty; recovery
  admits only original named directory entries, with exact driver marker,
  content and parent identity verification. Independent ordinary private
  origin checkout roots only, not linked/separate Git administration.
- Reuse the original offline Git approval lease, typed bounded private file
  loader, Store scope validation and checkout pins across restore/retention.
  The live host must independently exclude external writers, aliases,
  mounts, other Stores and retention users through settlement. Cooperating
  configuration writers must honor the held advisory lease on the same
  inode. This is not kernel isolation or automatic physical authority.
- Applied restore replay precedes configuration/driver/layout inspection;
  stable `cli:checkpoint-restore:<request-id>` namespace. Explicit recovery
  checks original semantic request fingerprint AND SessionBinding digest
  (no alternate baseline) before reclaiming the existing receipt/hazard set
  or probing a physical location. It inspects and publishes only the
  original completed restore; incomplete or ambiguous effects remain
  Unknown. Original generic restore recovery remains compatible. Corrected
  host recovery to keep the acquired fence alive through failed inspection's
  Unknown settlement as well as successful publication. No new schema,
  recovery descriptor, replay ledger or source registry.

Validation (L5, Rust 1.95.0): grouped real offline Git/SQLite
capture/restore/retention lifecycle 1/1, Store checkpoint owner 4/4,
Host source-checkpoint lifecycle 1/1. Grouped regression verifies exact
fresh and recovered worktree content, same retained history with fresh
local roots, held admission and empty queue, no new grants, refusal of
foreign destination entries and occupied approval, original candidate
identity across restart, wrong request/layout refused before inspection,
terminal replay without the approval/driver, unchanged source HEAD/index/
worktree and unrelated retention. Initial fixture expected a parent-Agent
link instead of a fresh history root; corrected to the existing contract.
Strict Store/Host/CLI all-target/all-feature Clippy, durable lib and minimal
all-target checks, full binary build, restore/capture/retention help and
required restore arguments smoke passed. Existing feature-specific warnings
remain. Unchanged driver/Process groups, broad CLI inventory discrepancy
and pinned Nix/native-platform qualification not rerun. Only isolated
fixture worktrees materialized; no real user restore or publication.

Next: exact live source-aware Actor/Turn admission if original owners are
free; otherwise original incomplete-capture/restore reconciliation and
remaining independent authority paths. Offline restore does not expose
source-bearing Actor admission, task-bearing/cross-Project restore, native
policy/grant publication, general physical containment, protected source
metadata or abandonment/cleanup CLI. Retain original source/driver custody
until exact proof; no blind retry or broad prune.

## Previous local implementation delta — 2026-11-25: configured offline Git checkpoint capture and exact recovery

Parent: `0c9eab3e8566fb9fc3fddc6a7a708f9b2dbd05ed` (offline Git retention
reconciliation), signature verified. Agent/Turn journal and resource CLI
owners still occupied; independent offline host slice, L5 only.

- Actual production consumer of the existing configured `git-native.json`
  approval: `aw checkpoint-capture --state-dir <private-store>
  <approval-root> <canonical-agent> <request-id>` with optional
  `--agent-source <name>` (repeat for exact named selection; default Auto),
  `--agent-note <note>` and `--agent-recover`. No new config schema; the
  existing config independently selects the exact Store generation, manager,
  actor, Agent, Sandbox revision, policy, and named binding/root identities.
  Offline capture requires manager = actor = authenticated local OS principal,
  existing exclusive Store owner, and the exact selected source set.
- The configured approval loader now composes a second independently
  authorized host-operation fence after current Store/source selection and
  before probing Git or provisioning private artifact namespaces. Existing
  configured/directed native callers share the same implementation. The
  offline command is explicit authorization of the bounded Git retention
  administration effect, separate from native filesystem read/write ceilings.
  It retains the live `NativeSourceApproval` read guard, approval file's
  exclusive advisory lease, and checked ordinary checkout/admin/object
  directory pins through the original Prepared/execute/inspect/publish owner.
  No SandboxGrant publication, Agent activation or inference. The host must
  protect all config, artifact, Store and Git backing, aliases and external
  writers/other retention users; this is not kernel or cross-Store isolation.
  Separate Git common directories and non-private checkout roots are refused.
- The capture owner retains its original request fingerprint (canonical Agent
  selector, canonical selection and note). Exact Applied replay skips approval
  loading and driver lookup, including retired results. Unresolved requests
  cannot be fresh capture; explicit `--agent-recover` checks the original
  complete semantic fingerprint before the original receipt/barrier is
  reclaimed. It can only inspect/publish already completed physical capture;
  incomplete/ambiguous retention remains unresolved and is never recaptured.
  Original generic trusted recovery APIs remain compatible. No second
  receipt, replay owner, schema or driver registry. CLI request namespace is
  `cli:checkpoint-capture:<request-id>`.
- Shared private Git maintenance helpers now serve both offline capture and
  retired retention reconciliation; no duplicate lease or checkout pin logic.
  No new cleanup/disclosure authority or runtime registration is inferred
  from this metadata/maintenance path.

Validation (L5, Rust 1.95.0): Store checkpoint owner 4/4, Host
source-checkpoint lifecycle 1/1, native source-Process integration 2/2,
grouped configured offline capture/recovery/retention regression 1/1.
The grouped real Git/SQLite fixture verifies stale approval and locked
config refusal, fresh capture, exact Applied replay without the config,
interrupted Prepared physical capture/restart, wrong request refusal
(including at the lower inspection boundary), exact recovery without
recapture, unchanged Agent/SandboxGrant/HEAD/index/worktree, and retained
unrelated live refs during retirement. Strict all-feature/all-target
Store/Host/CLI Clippy, durable lib, minimal all-target checks, full CLI
build, actual capture/retention help and required-argument smoke, scoped
fmt/diff passed. Existing feature-specific dead-code warnings remain.
The preceding Git repository implementation was unchanged; its 33/33
suite, broad CLI inventory discrepancy and pinned Nix/native-platform
qualification were not rerun. Physical effects tested only in private
fixtures; no actual user checkout captured, no publication.

Next: exact live source-aware Actor/Turn admission through the original
journal/queue/context owners if free. Otherwise independent substantive
physical source restore/reconciliation or protected metadata/Vault host
integration. Configured Git approval has an actual offline capture/recovery
consumer; native Actor tool activation, complete independent physical
containment, abandoned/incomplete capture cleanup CLI and captured-source
RPC/restore remain held. Do not confuse this offline host path with live
source-bearing execution.

## Previous local implementation delta — 2026-11-25: offline Git checkpoint retention reconciliation

Parent: `0e68089d9f5983b27325548fb667aa1940e45bb1` (configured signing
Vault activation), signature verified. Agent/Turn journal and resource CLI
owners still occupied; independent maintenance slice, L5 only.

- The original retained-source reconciler now has a fenced variant. Read
  the exact retired SourceSet under current Manage, unresolved restore and
  shared retention checks; acquire independent read-only approval outside
  SQLite; recheck the same set and authority under the immediate transaction
  before the existing cleanup claim. A denied preflight creates no new
  Unknown custody. The original compatibility method delegates to it.
  The live guard survives exact external effects and factual settlement;
  failure after claiming retains the original set and Unknown hazard.
- Git capture/retirement host and offline registered-driver path share one
  implementation. Verify and retain the original Repository objects for
  the complete selected set, then reuse exact no-deref expected-OID release
  on those objects. No rediscovery from stored locators after authorization.
  No new replay ledger, schema or driver registry. Already-cleaned retirement
  skips authority callback and Git lookup, even if the original root or driver
  has disappeared.
- Production workspace-feature CLI: `aw checkpoint-retention <absolute-private-approval.json>`.
  Explicit trusted local maintenance, **not** an Agent/model RPC, and never
  automatic. Requires an already existing private Store, exclusive owner,
  current source-Agent Manage, and an exact independent administrative
  approval. Reuses `sessions::open_sqlite_owner` and the installed Git driver
  (`AW_GIT` / build-pinned Git). The operation only releases exact retired
  Git refs and reconciles the existing Store; no live-checkpoint retirement,
  branch/index/HEAD/worktree deletion, GC, activation or inference.
- Approval format v1 (strict bounded JSON, max 1 MiB), in an existing
  owner-private canonical directory outside the Store and checkout roots:
  `version`, `store_directory`, `store_id`, `store_generation`, `manager`
  (authenticated OS PrincipalId), `checkpoint`, `repositories` (each
  `{name, repository, repository_identity:[volume, object]}`). Complete
  selected set in canonical name order; original anchor must belong to
  that checkpoint. The host chooses identities independently, never from
  a persisted grant or client path. Private ordinary checkout roots only;
  linked-worktree pointers/separate common-directory mappings unsupported.
  A host approval file is read under a real exclusive advisory lease held
  through settlement. Cooperating host writers must lock the same inode
  before editing/withdrawing; no replacement while live. The operator MUST
  independently protect the Store, approval, Git administration, objects,
  ref namespace, ancestors and aliases and exclude external writers/other
  retention users throughout. Directory pins and the lease alone are not
  kernel containment or cross-Store physical proof. No automatic general
  Git-native approval activation or broad cleanup permission.

Validation (L5, Rust 1.95.0): Store checkpoint suite 4/4; real Git
repository suite 33/33; Host source-checkpoint lifecycle 1/1; new offline
reconciliation 1/1 (live/incorrect approval denial, no preflight hazard,
changed-ref Unknown, exact restart cleanup, unchanged HEAD/index/worktree,
terminal replay without checkout/driver). Strict all-feature/all-target
Clippy for Store/Git/Host/CLI, durable lib and minimal all-target checks,
full binary build and actual required-approval CLI smoke all passed.
Initial empty Git filter corrected with the real repository suite; initial
fixture compile error (missing SessionBackend import) corrected. Existing
durable/minimal dead-code warnings remain. Pre-existing CLI inventory
fixed flag count differs from the preceding built binary; broad CLI
inventory suite and pinned Nix/native cross-platform qualification not
rerun. No deployment or publication.

Next: exact live source-aware Actor/Turn admission if the original owners
are free. Otherwise configured Git native authority activation, or the next
independent substantive source/Sandbox/Vault authority path. Offline Git
checkpoint retention now has a real narrow host consumer; general physical
containment, cross-Store/provider exclusion and Project retention-admin
capability remain outstanding. Source-bearing execution, capture/restore
RPCs and other projections remain held. Do not treat logical retirement or
this exact maintenance approval as wider execution or materialization access.

## Previous local implementation delta — 2026-11-25: configured signing Vault activation and binding RPCs

Parent: `78a4c54c1bd33e93b395550df7c61433d4c3edf1` (replay-safe logical
checkpoint retirement), signature verified. Original Agent/Actor/Turn
journal and resource CLI owners remain concurrently occupied; source-bearing
admission stays held. L5 only.

- Explicit local Actor-owner stdio `--agent-signing-vault-root` activates the
  existing configured signing provider in the typed VaultProvider registry,
  retaining its live handle for the exact bound Agent. Requires the original
  tool-free durable Session/Actor host. The provider directory must already
  be canonical/private and contain the existing validated configuration and
  encrypted keys. Observed execution/Store layout overlap is refused;
  the trusted host must independently protect aliases, ancestors, mounts
  and other writers for the provider lifetime. No physical containment
  claim, implicit grant, model-supplied path, key, actor or scope.
- Optional `AgentVaultPort`: `agent_vault_list(ref=.)` requires the explicit
  host metadata capability and current Manage; only current exact-Agent
  redacted binding summaries (name/projection/grant revision/status), never
  provider/entry/authority/key metadata. `revalidation_required` is not
  authorization. `agent_vault_set(ref=., name, binding, rev)` accepts the
  exact typed entry/projection or explicit null to remove. Only configured
  broker/env decisions are supported. No broker invocation or Process
  admission RPC. Startup does not grant any Vault entry.
- Both original grant mutations and authenticated host mutations share
  the original Store transaction body. Host replay uses the existing
  indexed immutable commit-log identity (active user + namespaced request
  ID), original typed request fingerprint including literal contextual
  selector, and exact settled Agent/revision. Replay lookup precedes
  contextual resolution/provider admission; fresh mutation rechecks
  Manage, writer, CAS and the actual live provider guard through the same
  commit. Even an accepted no-op consumes the identity. Exact replay does
  not regrant or append a fact; mismatched replay denied; lost disclosure
  returns opaque `prior_invocation`. No parallel ledger/schema, secret
  receipt or new mutation owner. Removing a binding never removes keys.
- Fixed a preexisting tool-free startup mismatch: local durable hosts
  no longer register model-facing Event tools in tools-off mode, so the
  real Actor-owner attachment can enforce its existing no-tools guard.
  Tool-enabled Event registration and the Store Event owner are unchanged.

Validation: on L5 (Rust 1.95.0): existing signing Vault owner group **2/2**,
headless protocol **8/8**, source-Process integration **2/2**; actual
configured Host + Actor attachment + stdio dispatch regression **1/1**
(after the tools-off startup correction), including live broker proof,
replay after withdrawal/restart, wrong authority/selector/projection,
no-op identity consumption, removal preserving the encrypted key and
redacted metadata. Strict Store/Host/CLI all-target/all-feature Clippy,
durable-only lib and minimal all-target checks, full CLI build and actual
flag/required Actor-owner smoke passed. Initial lint caught an unnecessary
unit expression; corrected before the final strict run. Existing
durable/minimal dead-code warnings remain. No live model request.
Pinned Nix/platform qualification and broad unrelated suites not rerun.
Store v60, Git recovery v4; no publication.

Next: exact live source-aware Actor/Turn admission when original journal,
context and queue owners are free; otherwise independent configured Git
authority/physical recovery or another remaining substantive Sandbox/Vault
integration. Configured signing activation and local redacted list/set
are landed; production broker/Process dispatch, independent provider and
protected metadata authority, other Vault projections and source-bearing
admission remain held. Do not infer physical isolation or provider access
from the management port.

## Previous local implementation delta — 2026-11-25: replay-safe logical checkpoint retirement

Parent: `94838c0caf1da105a7cf001892d630eaf66c99ec` (comprehensive handoff
refresh; preceding implementation `ffa8fc940fd82468925be3505adf7aa6082399b4`).
Both signatures verified. Original Agent, Actor/Turn journal and resource CLI
owners still concurrently occupied; this independent resource slice leaves
source-bearing admission held. L5 only.

- New optional `CheckpointDeletePort` on the existing authenticated
  `StdioAgentStatePort`. Explicit local Actor-owner stdio
  `--agent-checkpoint-delete`, independent of create, read and restore.
  The existing exact durable Session/tools-off restrictions remain.
  Request `checkpoint_delete` accepts only `id`; ordinary connection
  duplicate-ID/budget/parameter gate precedes dispatch. No client-supplied
  cleanup flag, authority, source selector or driver/provider locator.
- `SessionStore::checkpoint_delete_host` composes the original retirement
  owner (`retire_in` also used by `checkpoint_delete`). One immediate Store
  transaction checks current source Agent Manage and exact Project scope,
  rejects unresolved restores, and retires the row without rewriting
  history, advancing Agent rev or touching retained anchors. No implicit
  Project-admin capability or physical deletion.
- Existing immutable indexed `commit_log.event_id` owns replay, derived
  from active user + namespaced request ID (`rpc:stdio:checkpoint-delete:{id}`
  on stdio); exact checkpoint ID in the event entity is the complete request
  semantics. Replay precedes fresh admission; differing target denied.
  `checkpoint.retired` is the one actual transition. A new authorized
  request on an already-retired row receives its own local-only
  `checkpoint.retirement.acknowledged` fact so that its ID cannot later be
  reused for another target. Exact replay appends no event and returns
  `retired`, or opaque `prior_invocation` after loss of current Manage or
  Project scope. No checkpoint metadata in either response. No new ledger,
  schema, event delivery route or driver owner.
- Retired anchor rows remain the existing cleanup intent; physical release
  requires separately authorized exact external/provider fences and the
  original retained-source reconciler. The RPC never invokes cleanup,
  probes drivers, materializes sources or implies GC safety. Complete
  physical retirement/recovery integration and Project retention/admin
  authorization remain held.

Validation on L5 (Rust 1.95.0): checkpoint owner group **4/4** (capture,
restore, original retention and host retirement; retained anchors, single
actual retirement, current Manage loss, replay with missing driver), headless
protocol **8/8**, actual Store-backed metadata/construct/restore/delete
port **1/1** (wrong caller/Project, exact vs mismatched replay, new no-op
request identity, opaque prior invocation, reopen/rebind, unchanged Agent
rev). Strict Store/CLI all-feature/all-target Clippy, durable-only lib and
minimal all-target checks, full CLI build, real flag help and required Actor
owner rejection smoke, scoped fmt/diff passed. Initial command used the
binary name rather than Cargo package `aw-cli`; corrected and reran the
remaining gates successfully. Existing durable/minimal dead-code warnings
remain. CLI smoke tests opt-in parsing, not a live provider Session. Shared
builds include concurrently owned dependencies; commit contains only owned
paths. Pinned Nix 1.98.1, native platform/Bubblewrap and unrelated broad
qualification not rerun. Store v60, Git recovery v4; no publication.

Next: exact live source-aware Actor/Turn admission when original journal,
context and queue owners are free. Otherwise take the next independent
production authority/containment or physical recovery integration from the
comprehensive handoff. Configured Git/signing approval activation and
remaining source-bearing capture/restore, task-bearing restore, protected
metadata disclosure, physical retention and other Sandbox/Vault authority
remain held. Do not repeat the completed logical checkpoint RPC slice.

## Previous local implementation delta — 2026-11-25: replay-safe empty-baseline checkpoint restore

Parent: `077ac07803d9fa19db9743393cc4e68f2a6f4676` (replay-safe history
checkpoint construction). Parent signature verified. Original Agent/Turn
journal owners and resource CLI remain concurrently occupied; source-bearing
admission remains held.

- Reusable `aw_host::checkpoint_baseline::EmptyCheckpointRestore` composes
  the original `checkpoint_replay_restore` / `checkpoint_restore_baseline`
  owners. Explicit trusted Project, caller, current host execution-binding
  template and independently selected destination root; not another history
  constructor, layout registry, grant or recovery ledger. The helper uses
  the existing platform dependency in the `source-effects` feature, with
  no new locked dependency versions. No Git driver needed for this slice.
- Fresh restore requires current checkpoint view, same source/destination
  Project, a live checkpoint with no captured anchors (history-only or
  empty Auto), and a canonical existing private empty directory. Refuses
  task-bearing or captured-source restore; never substitutes empty history
  for captured sources. Uses original Store history derive/share, Project
  create/writer, fresh layout and atomic Agent/Sandbox publication checks.
  Explicit `private` (default), `inherit`, custom ACLs use original parser
  and lower authority. Returns redacted Agent snapshot, Sandbox ref and
  source coverage. No activation, queue, provider invocation, directory
  creation, deletion or materialization on this host path.
- `checkpoint_restore` optional stdio port enabled only by explicit
  `--agent-checkpoint-restore-root <absolute-canonical-private-directory>`
  with the existing `--agent-actor-owner` / `--agent-stdio` local tool-free
  exact durable Session mode. No model/client root, provider, authority or
  layout selector. Request fields `id`, `project?`, `title?`, `task?`,
  `access?`; task is unsupported on fresh restore. Namespace the original
  authenticated request as `rpc:stdio:checkpoint-restore:{id}`. Execute
  after the ordinary connection duplicate-ID/budget/parameter gate, not
  on the speculative live reader. Creation capability stays independent.
- Exact replay precedes any destination inspection and fresh admission;
  original semantic mismatch denied and result Project/disclosure rechecked.
  Original receipt remains replayable even after checkpoint retirement,
  Store reopen or missing/consumed destination. On fresh admission retain
  the original platform directory identity through publication; reject
  lexical overlap and exact identity alias with Store state/current host
  execution layout. Store checks exact known occupied layout. The trusted
  host MUST independently protect the selected baseline and ancestors
  from other layouts, physical aliases, mounts and external writers; path
  checks, permissions and pins are observations, not tenant isolation.
  No global physical containment or complete all-layout ancestor proof.
  No new persistence schema, source authority or frozen Sandbox changes.

Validation on L5 (Rust 1.95.0): full headless **8/8** (restore dispatch,
duplicate IDs, no client root); grouped actual Store-backed metadata/
construction/restore **1/1** (missing/nonempty/protected baseline refusal,
no implicit creation, task/Project refusal, fresh Agent/Sandbox publication,
occupied root rejection, mismatch denial and replay on durable reopen after
retirement/missing layout); original restore-owner exact history/captured
sources/recovery **1/1**. Strict Host/full-product all-target/all-feature
Clippy, durable-only lib and minimal all-target checks, actual full binary
build and CLI opt-in dependency smoke, scoped fmt/diff passed. Initial
ACL-parser argument mismatch and test assumption that restored local head
must equal retained source head corrected; the original restore owner
creates a new local root over the exact immutable history base. Existing
minimal/durable warnings remain. CLI smoke only validated opt-in parsing;
actual publication covered by the real Store port regression. Shared builds
include concurrent dependencies; signed tree contains only owned paths.
Pinned Nix 1.98.1, Windows/macOS/Bubblewrap and unchanged broad suites not
rerun. Store v60, Git recovery v4; no publication.

Next: exact live source-aware Actor/Turn admission when original journal
owners are available; resource CLI startup composition remains occupied.
Otherwise choose a substantive independent actual host authority consumer
or remaining sealed resource surface. Task-bearing/captured-source restore,
checkpoint retirement RPC, independent physical retention cleanup and
protected metadata disclosure remain held; do not infer their authority
from this empty baseline restore.

## Previous local implementation delta — 2026-11-25: replay-safe history checkpoint construction

Parent: `1518684de8c74fe9c5df1f65765b9bbc71a921ec` (protected source metadata
and checkpoint reads). Parent signature verified. Original Agent/Turn journal
owners and resource CLI remain concurrently occupied; source admission held.

- Explicit local stdio `--agent-checkpoint-create` (requires the existing
  `--agent-actor-owner` and `--agent-stdio` exact durable Session binding;
  tools off and original Actor-owner restrictions unchanged) enables the
  optional `CheckpointCreatePort`. Default off, read capability independent.
  Reuses the authenticated `StdioAgentStatePort`; no new runtime owner.
  The sealed RPC accepts `ref` (default `.`), `sources` (`none` or `auto`,
  default `auto`) and optional `note`. `none` captures settled immutable
  history; Auto succeeds only when the effective Sandbox has no required
  SourceBindings (ephemeral bindings omitted). Required or explicitly
  selected source capture remains held; no fallback to `none`.
- `CheckpointCreateScope` and `checkpoint_create_history_host` compose the
  existing history/empty-Auto Store publication and original replay owner.
  The literal ref and complete semantics are fingerprinted before replay;
  resolve `.` only on fresh admission, require same Project and current view.
  A matching replay returns the original checkpoint identity, with current
  disclosure/Project checks, even after current Agent rebinding or retirement.
  Existing lower constructors continue to use their original fingerprints.
  Authenticated stdio request IDs use `rpc:stdio:checkpoint:{id}` in the
  existing caller-scoped receipt; no new ledger, synthetic evidence, or
  schema. Agent rev remains unchanged. No driver probes or physical effects.
- The new constructor executes on the ordinary RPC request path after the
  connection's duplicate-ID/budget/parameter validation, rather than in the
  speculative live input reader. It therefore queues behind an active RPC
  operation. The lower owner still supports settled-history capture during
  a live Turn; no new concurrency guarantee claimed. The previous read port
  and existing live routes are unchanged. `checkpoint_restore` and
  `checkpoint_delete` remain unavailable as host RPCs; no physical retention
  cleanup or source-bearing admission promotion.

Validation on L5 (Rust 1.95.0): original checkpoint owner **1/1**, grouped
Store-backed real metadata/construction port **1/1** (history/empty-Auto,
current ACL and Project scope, literal-ref and coverage mismatch, changed
current Agent on durable reopen, retired replay tombstone, unchanged Agent
rev), headless **8/8** (optional capability, strict params, duplicate-ID
constructor rejection), full product all-target/all-feature check, strict
Store/full-product Clippy, minimal all-target check, actual full binary build
and CLI opt-in dependency smoke, scoped fmt/diff passed. Existing minimal
dead-code warnings remain. CLI smoke checked parsing/opt-in, not a live
provider session; actual Store-backed effects covered by the port regression.
The original required-source Auto guard remains in the Store; full physical
capture qualification was not rerun. Shared builds include concurrently
owned dependencies; signed tree contains only owned paths. Pinned Nix
1.98.1 and native cross-platform qualification not rerun. Store v60, Git
recovery v4; no publication.

Next: exact live source-aware Actor/Turn admission when original journal
owners become available. Resource CLI startup composition remains occupied.
Otherwise take the next independent actual host authority consumer or sealed
resource surface. For checkpoint restore/retirement preserve replay-first
publication, existing constructor and physical retention owners; do not
infer capture or disclosure authority from history checkpoint capability.

## Previous local implementation delta — 2026-11-25: protected source metadata and checkpoint reads

Parent: `44d92bc0cfe0eff269942e49c8b9832dbb76aa62` (configured Git native
source authority). Parent signature verified. Original Agent/Turn journal
owners and resource CLI remain concurrently occupied; source admission held.

- Existing `StdioSandboxPort` now projects the actual named source summaries
  instead of the previous empty placeholder. `sandbox_get` includes them by
  default; the existing `include:["sources"]` remains supported. `sandbox_list`
  returns source counts; `sandbox_sources_list(ref)` returns exact ref, rev
  and the redacted summaries. Existing current Project checks remain in force.
- Optional authenticated `CheckpointReadPort` uses the original stdio reader
  and live-result transport. The product implements it on the same bound
  `StdioAgentStatePort` (no extra Store or host state). `checkpoint_list` takes
  current/canonical same-Project Agent `ref` (default `.`), `limit` 1..64
  (default 16) and the original opaque checkpoint-ID cursor. Returns `ref`,
  `items`, `next_cursor`. `checkpoint_get` takes `id` and optional empty
  `include`; no extension views available. Both use original Store metadata
  reads with current Agent view authorization, same-Project host scope, no
  driver probes or materialization. List includes live checkpoints only; get
  can show a retired replay tombstone. No construction/restore/retire RPC.
- Explicit allowlists project history base/head, coverage, lifecycle, note,
  created time and source names, public driver kinds, access (`ro`/`rw`),
  checkpoint policy and compatibility; Sandbox bindings also report binding
  rev. Extension kinds are generic `extension`, not provider/extension IDs.
  Raw paths, source/retention/anchor payloads and layout digest withheld;
  no independent metadata-read disclosure route yet. Oversized metadata
  responses fail before emission, preserving the connection for smaller pages.
- Existing capability handshake advertises checkpoint reads only for a
  supplied optional port and keeps unsupported mutation operations false.
  No new model tool, schema, source authority, recovery route or actor gate.
  Reuses the original request validation and current Project/ACL owners.

Validation on L5 (Rust 1.95.0): real Store-backed grouped metadata port
regression **1/1** (actual source-bearing Sandbox, history-only checkpoints,
redaction, ACL/Project scoping, cursor pagination and retirement read), full
headless protocol **8/8** (bound/unbound negotiation and strict parameters),
full product all-target/all-feature check, strict full-product Clippy,
minimal all-target check and scoped fmt/diff passed. Initial JSON capability
macro recursion limit fixed by factoring the handshake object; no crate-wide
recursion-limit increase. Minimal existing dead-code warnings remain. The
new test does not capture a source-bearing checkpoint end-to-end; its lower
capture/metadata owner remains unchanged. Shared builds include concurrently
owned dependencies; signed tree contains only owned paths. Pinned Nix 1.98.1
and platform-specific qualification not rerun. Store v60, Git recovery v4;
no publication.

Next: exact live source-aware Actor/Turn admission when original journal
owners become available. Resource CLI remains occupied. Otherwise take a
substantive independent host authority/containment consumer or the remaining
sealed host resource surface, preserving replay-first publication and real
independent disclosure. No automatic grant/admission from metadata.

## Previous local implementation delta — 2026-11-25: configured Git native source authority

Parent: `3d2fd314cbaf8cccb6bdd0c69ab7d39cd6c9b559` (source-aware single-link
native capabilities). Parent signature verified. The original Agent/Turn
journal owners and resource CLI remain concurrently occupied; source-bearing
admission remains held.

- `GitNativeSourceResolver::provision_configured_approval(manager, root)`
  consumes explicit trusted-host configuration from `root/git-native.json`.
  The canonical existing owner-private root also owns the original durable
  artifact namespaces; the existing platform private-file open rejects aliases
  and unsafe file permissions. Bounded v1 JSON (1 MiB; existing source-set
  limit; unknown fields denied). The configuration is never an Agent input,
  automatically discovered file, or serialization of a durable grant.
- Config fields: `version` (1), `store_directory` (canonical),
  `store_generation` (current `local_process_info().store_generation`),
  `manager`, `actor`, `agent_ref`, `sandbox_ref`, `sandbox_rev`, `policy_ref`,
  `base`, `directories`. Each directory specifies `name`, `repository`
  (canonical), `repository_identity` (volume/object pair), `binding_rev`,
  `access` (existing SourceAccess encoding). These are independently selected
  host facts; no ambient repository discovery. Requires the actual active
  exclusive Store owner and exact manager. The original Store authorization
  and exact Sandbox selection occur before Git probes. Config and artifact
  state must lie outside the entire layout, including unselected siblings.
  Existing complete-set materialization and artifact-state checks still apply.
- Reuses the original approval provisioning, typed registered Git driver,
  private artifact owner, and `NativeSourceApprovalSpec` validation. A fresh
  random authority ref with generation 1 on each activation prevents reuse of
  previous persisted grant evidence; publication is the existing explicit
  revision CAS. The returned approval composes directly with
  `GitNativeSourceHost::new` and its original native route. No second registry,
  Store schema, recovery route or model-facing policy knob. Revoke the old
  owner before changing policy/reactivating; editing the file is not a live
  revocation. The caller must independently exclude external writers and
  mount/ancestor aliases and protect the config/state root. File permissions,
  observed identities and configured policy are not tenant isolation.
- The existing grouped real Git native-route regression now uses configured
  approval for actual effects. Rejects missing/aliased/unknown-field config,
  wrong manager, Store generation or Sandbox before namespace provisioning;
  confirms explicit grant publication, fresh authority on reactivation and
  unchanged original receipt, read/write/alias/recovery/revocation semantics.
  No automatic product startup selection or source-aware admission promotion.

Validation on L5, installed Rust 1.95.0: focused configured native regression
**1/1**, source Process/Git native **2/2**, non-Git native **1/1**, strict Host
all-target/all-feature Clippy, full product all-target/all-feature check,
durable-only lib check (existing dead-code warning), scoped fmt/diff passed.
Feature-scoped direct dependencies reuse the existing locked platform,
serde and getrandom versions. Shared builds include concurrently owned
changes; the signed commit contains only owned paths. Pinned Nix 1.98.1,
Windows/macOS/Bubblewrap and unchanged broad suites not rerun. Store v60,
Git recovery v4; no publication.

Next: exact live source-aware Actor/Turn admission when original journal
owners are available; resource CLI composition remains occupied. Otherwise
choose a substantial independent production authority consumer, not another
configuration wrapper or repeated provisioning check. Physical containment
and remaining source Process/Job/Vault/public surface remain held pending
actual authority and original owner participation.

## Previous local implementation delta — 2026-11-25: source-aware single-link native capabilities

Parent: `9121572780b24e3c4fd382016e6914d818b5d183` (trusted native-shell
startup containment). Parent signature verified. Original Agent/Turn journal
owners and resource CLI remain concurrently occupied; admission remains held.

- Existing Unix `CapabilitySet` supplies `open_prepared_single_link_with_exclusions`:
  opt-in single-link requirement for nondirectory objects on the original
  descriptor-backed Root, using a shared check over existing link metadata.
  Ordinary capability and Root constructors retain their existing hardlink
  semantics. No new backend, recursive startup scan or separate effect owner.
- Explicit final-component resolution, regular-file reads/streamed updates,
  metadata and staged publication use the same policy. Aliased entries are
  unaddressable/unsupported in listing; no payload or size/time metadata is
  returned for them. Bounded recursive lifecycle preflight rejects aliases
  before publication; direct transfer/rename/removal and staged target checks
  use current link evidence. Internal artifact cleanup retains its original
  exact custody contract, not an external capability.
- Native source approval and the actual approved native layout (including Git
  and non-Git execution and recovery) opt into the policy. Real host regression
  refuses hardlinks to unapproved files and protected Git administration.
  Grouped lower regression covers read/metadata, indirect symlink resolution,
  staged write, recursive copy/move/remove, late target link before commit,
  ordinary hardlink compatibility and normal single-link publication.
- This is conservative: even multiple links entirely within one source are
  denied. Observed link counts do not exclude racing outside writers, mount
  aliases or arbitrary Process access. The host's independent physical
  authority remains required. Windows source single-link constructor refuses
  unsupported use rather than downgrading; Windows and other Unix runtime
  qualification remain pending. Physical mount/config-v13 unchanged.

Validation on L5, installed Rust 1.95.0: full Unix filesystem **42/42**,
source Process/Git native route **2/2**, non-Git native route **1/1**, strict
Unix filesystem/adapter/Host all-target/all-feature Clippy, full product
all-target/all-feature check and scoped fmt/diff passed. Initial compile
helper qualification and redundant platform casts corrected before final
all-green rerun. Shared builds include concurrent dependencies; commit tree
contains only owned changes. Pinned Nix 1.98.1, Windows/macOS/Bubblewrap and
unchanged broad suites not rerun. Store v60, Git recovery v4; no publication.

Next: original source-aware Actor/Turn admission when its journal owners are
available, otherwise the next independent actual production authority consumer.
Resource CLI startup composition remains occupied. Do not treat single-link
checks, directory pins or installed definitions as independent physical authority.

## Previous local implementation delta — 2026-11-25: trusted native-shell startup containment

Parent: `9566d10ef3578b0834d30d74dfc8a944fe9f60b3` (exact SourceDriver
ownership and complete artifact-state preflight). Parent signature verified.
Original Agent/Turn journal owners and resource CLI remain occupied.

- Explicit host startup environment `AW_LOCAL_SHELL_CONTAINMENT` selects the
  existing typed `ContainmentRequirement`: unset or `best-available` preserves
  legacy behavior; `closed-descendants` requires the stronger guarantee.
  Invalid/empty/non-Unicode values reject startup, never fall back. Shared
  `aw::context::local_shell_containment_from_env` captures it once before
  normal Agent state/executor setup in full/minimal/stateless entry points.
  The scheduled owner validates before claiming work and passes the captured
  minimum into its ordinary Agent execution. Web-owner construction and
  existing runtime/session rebuilds carry the same cloned `LocalToolOptions`.
- The existing native shell Process/finite Job/Graph owner enforces the
  minimum and runtime binding. No new model/profile/session selector or
  additional executor. No tool authority conferred, no filesystem containment
  claim. Current Unix DirectScope refuses strict shell launches before spawn;
  native Windows Job support remains unqualified on L5. This applies only
  to the configured local native shell, not independent source routes, MCP,
  external tools/extensions, remote execution or human terminal sessions.
  README documents the operator setting and boundaries.
- SDK defaults stay unchanged; embedders can still supply typed minima
  explicitly. No frozen Sandbox/backend, schema or admission changes.

Validation on L5 (Rust 1.95.0): shared config regression **1/1** with full
features and **1/1** stateless; original direct/finite/Graph strict shell
runtime **1/1**; full and minimal all-target checks, strict full-product
all-target/all-feature Clippy, full binary build and actual CLI smoke (invalid
setting exit 2; valid strict setting accepted for metadata-only profile
listing), scoped fmt/diff passed. Minimal/stateless retain existing dead-code
warnings; existing minimal formatting preserved. The CLI smoke did not invoke
a provider or execute a shell; actual refusal covered by the existing runtime
regression. Shared builds include concurrent dependencies, signed tree contains
only owned paths. Pinned Nix 1.98.1 and platform-native qualification not
rerun. Store v60, Git recovery v4; no publication.

Next: exact live source-aware Actor/Turn admission remains the priority once
original journal owners become available; resource CLI still needs its owner
to adopt driver startup composition. Otherwise select an independent real
physical-authority/containment consumer. Do not infer global containment or
source authority from the local native shell setting.

## Previous local implementation delta — 2026-11-25: exact SourceDriver ownership and complete artifact-state preflight

Parent: `80f1ca09ae6129266410c099d103be94794c54f1` (persistent signing Vault
provisioning). Parent signature and clean owned paths verified. The original
Agent/Turn journal owners and resource CLI remain concurrently occupied;
source-bearing admission remains held.

- `SourceDriverHandle<T>` now binds the exact live registry owner, matching
  the existing SandboxDriver and VaultProvider handle semantics. A single
  process-local Arc identity is shared across registry clones/readers/handles;
  equality and typed retrieval reject a foreign registry even when stable
  key, schemas, concrete type and registration revision all match. Durable
  `DriverKey`/schema pins and restart compatibility are unchanged. Consumers
  resolve a fresh typed handle from the current Store after registry restart.
  No persisted registry identity, additional lookup owner or authority grant.
- `validate_source_artifact_state` is the shared read-only preflight for
  existing owner-private canonical state, disjoint protected directories and
  observed exact directory aliases. Existing single-root namespace open/reopen
  uses it; Git provision/recovery validates the complete approved checkout,
  Git directory and common-directory set before opening any namespace.
  The existing Git layout exclusions also reject duplicate physical checkout
  identities. Verify each actual Git materialization against its independently
  supplied location before preflight; reuse the verified repositories in
  recovery's actual layout pin rather than repeating Git discovery. The
  original recovery authorization/receipt and artifact owners remain intact.
- Real grouped native regression rejects state under the later selected source
  and its Git admin before creating any namespace. Registry regression and
  product startup restart regression distinguish durable compatibility from
  a foreign/previous runtime handle. No new artificial evidence fixtures.
- Scope: validation of exact observed directories and lexical separation is
  not physical mount/ancestor-alias containment, nor a lock excluding external
  writers. The independent host still owns that guarantee. Provisioning is
  not transactional across namespace I/O failures; this change prevents known
  complete-set layout conflicts before namespace mutation. No automatic source
  activation, recovery by persisted locator, or grant widening.

Validation on L5, installed Rust 1.95.0: original source Process/native route
**2/2**, SourceDriver registry **1/1**, private artifact owner **8/8**, grouped
Git checkpoint/restore/construction recovery **1/1** (159.49 s), full product
startup/restart **1/1**; strict AgentCore/adapter/Host all-target/all-feature
Clippy, full product all-target/all-feature check, scoped fmt/diff passed.
Shared checkout builds include concurrently owned dependencies; only exact
owned paths enter the signed commit. Pinned Nix 1.98.1, Windows/Bubblewrap,
and unchanged broad suites were not rerun. Store v60, Git recovery v4; no
publication.

Next: coordinate original live source-aware Actor/Turn admission and resource
CLI composition when their owners become available. Otherwise choose the next
independent production host physical authority/containment consumer, without
repeating completed provisioning/structural work or claiming that directory
observations establish live external authority.

## Previous local implementation delta — 2026-11-25: persistent signing Vault provisioning

Parent: `e2f3e667fd7438bb317f0fccb19e8e0dfcf48288` (production Git SourceDriver
owner-open registration). Parent signature and clean owned paths verified.
The original Agent/Turn journal owners and resource CLI remain occupied; this
cut consumes the existing VaultProvider, VaultGrant and Process projection
primitives independently without promoting source-bearing admission.

- `LocalSecretStore::open_existing` is a reusable no-initialization open of an
  existing private encrypted backend. Missing directories/master never cause
  creation or replacement. Normal `open` retains its existing initialization
  contract; both paths share the same cipher construction.
- `SigningVaultProvider::open_configured(store, root)` explicitly loads an
  existing owner-private `root/signing.json` and dedicated encrypted backend.
  Requires an exclusive durable Store owner, canonical private provider root
  separate from the Store's canonical directory, bounded v1 config (1 MiB,
  1024 entries), distinct entry IDs/key refs, and exact registered subjects,
  scopes, supported projections and valid signing keys. No partial provider is
  returned on failure. The host registers the result in the existing
  `VaultProviderRegistry`; no implicit discovery, Agent grant, secret copy or
  new database. No provider config or raw key bytes belong in Agent state.
- Host configuration shape: `version: 1`, `provider: DriverKey`, `entries`;
  each entry contains `entry`, `key_ref` (existing opaque SecretStore version),
  `agent_ref`, `name`, `projection` (broker/env), `scope`, `actor`, `manager`.
  `provider` uses the existing DriverKey JSON representation. The config owner
  provisions the dedicated key via the existing SecretStore before activation.
  The provider root and its ancestors must be independently protected from
  Agent access and other writers; the lexical Store-root check is not physical
  mount/alias containment. No automatic product/CLI activation or file watcher.
- Configured mode retains external key-version custody; dynamic `provision`
  is refused, live `revoke` removes the decision without deleting configured
  key material. Withdraw live authority before changing persistent config;
  durable withdrawal requires the host to remove the entry from config as
  well. Explicit reactivation mints fresh provider authority; old Agent grants
  remain stale until current manager explicitly attaches again. There is no
  automatic config reload or regrant. This is not retroactive erasure of
  already materialized Process proofs.
- Both managed and configured signing use the same entry policy construction,
  provider-held live guard and key retrieval. In-memory key digest rejects
  delete/reuse of a key ref with changed bytes at attachment and actual
  broker/Process proof generation. No digest persisted or publicly projected.
  Rotation/revocation stays with the original provider owner.

Validation on L5, installed Rust 1.95.0: signing Vault **2/2** (new real
configured backend/restart plus existing managed-provider regression),
SecretStore **6/6**, original source Process host **2/2**, strict Store/Host
all-target/all-feature Clippy, full product all-target/all-feature check,
scoped fmt/diff passed. No pinned Nix 1.98.1 or Windows/Bubblewrap qualification
claimed; unchanged broad suites not rerun. Shared checkout builds include
concurrent dependency changes; commit tree includes exact owned paths only.
Store v60, Git recovery v4; no publication.

Next: exact live source-aware Actor/Turn admission when original journal
ownership is available. Resource CLI still needs startup composition with its
owner. Otherwise choose one actual independent physical-authority/provisioning
or containment consumer; do not treat configured provider or installed driver
as source execution authority. Remaining Vault projections/host integration
and public surface remain held pending actual authority.

## Previous local implementation delta — 2026-11-25: install production Git SourceDriver at owner open

Parent: `def7bba2549567dce1c06877fd1d59857f7ea213` (trusted local shell
containment). Verified the previous signed checkpoint and clean owned paths.
The interrupted provisioning turn had made no source changes. The original
Agent/Turn journal paths and `src/resources_cli.rs` remain concurrently owned;
this cut does not modify them or enable source-bearing Agent admission.

- `sessions::open_sqlite_owner` registers the real built-in Git driver in the
  existing SourceDriver leaf before the exclusive Store's compatibility pass.
  Workspace-enabled builds use the trusted `AW_GIT` / build-time
  `AW_DEFAULT_GIT` executable selection, never ambient PATH lookup. Missing
  selection means an empty registry and ordinary degraded diagnostics; an
  explicitly selected invalid executable errors before opening the Store.
  No Git invocation, source discovery, layout approval, grant or activation
  occurs at startup. No new registry, configuration schema or execution path.
- Eager/lazy main product owner open, OAuth, scheduled execution and settlement,
  and the existing realm-checked team owner open share this composition.
  `SessionStore::open_with_sources` remains the original reusable Store entry.
  Durable-only and minimal/stateless feature boundaries stay independent of
  Git source effects. Trusted-local direct mode remains unchanged.
- `SourceDriverRegistryReader::handle<T>` and `SessionStore::source_driver_handle`
  resolve a current native definition from the actual installed leaf by stable
  key and concrete type. They reuse existing schema/registration identity and
  `get`, not a parallel catalog or a source authorization token.
- One real Git + SQLite restart regression exercises invalid configured path
  refusal, source-free creation, live Sandbox source metadata, unavailable
  driver degradation, compatible reinstallation even while the checkout is
  absent, type mismatch refusal, held source-bearing construction and ordinary
  source-free activation. Startup schema compatibility remains distinct from
  physical identity, live policy and external-effect authority.

Validation on L5 (installed Rust 1.95.0, not the unavailable pinned Nix
1.98.1 environment): product startup regression **1/1**, typed registry **1/1**,
existing durable SourceBinding migration/restart **1/1**, strict AgentCore/Store
all-target/all-feature Clippy, full product all-target/all-feature check,
durable-only library and minimal all-target checks, scoped fmt/diff all passed.
Durable-only has one existing dead-code warning; minimal has two. Builds include
concurrently owned dependencies in the shared checkout; the signed tree contains
only exact owned changes. Broad unchanged suites and platform-native
qualification not rerun. Store v60, Git recovery v4; no publication.

Next: coordinate the resource CLI owner to adopt the same startup composition;
original live source-aware Actor/Turn admission remains the priority when the
journal owners become available. Otherwise select an independent actual physical
authority/provisioning consumer. Installed Git is not authority to inspect an
arbitrary persisted source or automatically recover an external effect.

## Previous local implementation delta — 2026-11-25: trusted local shell containment

This checkpoint follows the signed comprehensive documentation parent
`cf0b131e3f6e7beb681060f4cbdaf430ff0df2b1` (implementation predecessor
`2b4fac33d8345f284ecfd3e0585f332c72037dc6`). Phase 3 remains underway. The
original Agent/Turn journal paths (`aw-agent-core/src/agent.rs`,
`aw-agent-core/src/journal.rs`, `aw-store/src/journal.rs`) remain concurrently
occupied; source-bearing production admission stays held. The dated comprehensive
handoff remains the historical design and implementation index, with this live
delta superseding its local checkpoint position.

- The existing trusted local `LocalToolOptions` supplies a typed
  `local_process_containment` minimum for the configured native shell only.
  Both Bash and PowerShell construction feed that minimum into the original
  shared shell registry. Default/CLI behavior stays `BestAvailable`; there is
  no new CLI/model selector, delegated authority, or filesystem isolation claim.
- `PipeSpec::prepare` validates host input and produces the same owned
  `PreparedPipeLaunch` as the existing driver path. The prepared Job-output
  launch shares the original spawn-control/custody and Process owner with
  ordinary prepared launch. Both local direct execution and the original
  finite Job/Graph ShellNode consume that capability. The source-fenced launch
  and its original independent authority/Prepared custody are unchanged.
- Exact shell runtime bindings include the stronger minimum without changing
  historical `BestAvailable` identities; subsequent weakening cannot satisfy a
  sealed strict plan. The original `JobHost` settles typed `NotStarted` versus
  `Unknown`, without inventing Process terminals. Foreground known no-launch
  failures project their actual retained diagnostic instead of an exit label.
  Strict closed-descendant containment refuses current Unix DirectScope before
  spawn; the Windows native Job path remains unqualified on this host.
- One grouped regression exercises standalone direct, foreground/background
  finite and multi-node Graph shell dispatch through the configured runtime:
  no markers, no fabricated ProcessTerminal, finished empty output streams,
  factual retained denial, exact strict runtime bindings. Existing default
  behavior and monotonic binding tests remain covered. The shell fixture now
  retains the actual configured JobRuntime instead of constructing a duplicate.

Validation on L5: grouped regression **1/1**, complete adapter all-feature
library suite **259/259**, strict adapter all-target/all-feature Clippy, original
source Process host regressions **2/2** with `git-source-effects`, full and
minimal `aw-cli` all-target checks, scoped Rust formatting and owned-path diff
checks passed. Minimal retains two existing dead-code warnings. The pinned
1.98.1 Nix shell could not evaluate offline (missing flake input/SSL CA setup);
validation used the existing installed/cached Rust 1.95.0 toolchain. Literal-only
minimal CLI and web-test changes preserve their pre-existing formatting. Builds
ran in the shared live checkout including concurrently owned dependencies; the
signed checkpoint tree is constructed from the exact expected parent plus only
these owned paths. Broad Store/workspace runtime and Windows/Bubblewrap native
qualification were not rerun. No schema changes (Store v60, Git recovery v4),
release/mount changes, UX changes, or publication.

Next: exact live source-aware Actor/Turn admission across the original Agent,
Actor, TurnJournal, context and queue owners once ownership is available;
otherwise continue one independent production physical authority/provisioning or
containment consumer. Do not repeat the completed structural mutations or enable
unsupported routes.

## Current authoritative snapshot — 2026-11-25

**R6 + the shared Process/release-correction amendment are SEALED and published. Phase 0B is
complete and published. Phase 1 is COMPLETE and published. Phase 2 is COMPLETE and published: v44 Event projection,
one shared private EventScan, v45 source-local Event authorship, v46 durable Event read/wait, v47
exact-Project wildcard placement, v48 durable subscription state, v49 replay-safe typed EventInput delivery,
v50 disclosure/causal execution closure, v51 EventTypeRegistry + custom Event publication, the model-facing
`events_publish` / `events_subscribe` adapter, v52 EventHandler definition/activation/receipt ownership,
v53 same-store cross-Domain Event-universe completeness, and v54 serialized v36 delivery cutover +
compatibility provenance are implemented locally. Phase 3 is now UNDERWAY with the first final
SourceDriver leaf plus durable DriverKey/Prepared/ExternalEvidence vocabulary and v55 named
SourceBinding persistence/restart compatibility, built-in Git clean/dirty capture/private retention,
explicit gitlink semantics, isolated Prepared restore, v56 immutable Checkpoint/SourceSet
persistence with trusted history-only replay, v57 indexed construction receipt/source
recovery custody, Store-local complete-set source mutation barriers, receipt-bound
checkpoint capture preparation, exact restart inspection/recovery and evidence-fenced atomic
checkpoint publication, receipt-bound non-destructive restore preparation/restart inspection
and atomic held Agent + fresh source-bearing Sandbox restore publication, plus v58 independent
SandboxGrant evidence/source-access preflight, typed SandboxDriver/fenced source-effect
handoff, original PipeProcess source-aware host composition and direct journal-linked
source-effect custody/terminal recovery, and pinned native single-source filesystem route
with deferred post-journal settlement, concrete registered Git materialization resolution,
root-free native-only tool registration, live native source approval, explicit Actor host
activation selection, quiescent metadata-only source binding mutation, checkpoint
retirement/retained-anchor reconciliation, source-bearing Sandbox logical close and
exact closed-Sandbox materialization reconciliation with proven retained-layout release,
managed Git restore-materialization release with original Applied restore provenance,
metadata-only fresh baseline restore with explicit None/empty Auto coverage, and
unpublished capture/restore candidate reconciliation, shared custom initial history
ACL construction, captured-source restore initial-task custody/publication,
task-only baseline restore/recovery, concrete fenced Git checkpoint capture/restore/
retention reconciliation, managed closed-Sandbox retirement, effectful versioned
baseline restore host consumers, and v59 Agent VaultGrant references with the final
staged VaultProvider leaf, concrete local signing broker, fenced Process proof
projection, interrupted source-effect custody recovery and worker-owned native
and finite Process quiescence, marked Git private-index scratch reconciliation,
exact-subset unpublished Git restore abandonment and verified metadata-only final
source detachment, independently approved multi-source native filesystem
realization, durable native artifact custody/recovery and exact Store-backed Git
native approval provisioning, shared finite Vault Process settlement, v60
Project-scoped standalone versioned Sandbox construction, same-Project
required-source Sandbox derivation, exact managed-source structural removal,
versioned attachment (including first source into an empty layout) and replacement
with per-binding materialization provenance, exact partial replacement recovery,
and enforced minimum Process containment are implemented locally.
Materialized/provider audience expansion remains Unknown until its provider-held principal fence exists, but
it no longer blocks Phase-2 completion. Real-Bubblewrap worker-retirement and Windows-native Process
qualification remain explicitly deferred evidence and are not claimed green.**

Verified publication truth:

```text
AW remote main                  4ddeed8d0023cd0222633fc496f0d252e3dda54c = Share finite source Process settlement with Vault projection
AW R6/Phase-0 publication       20a63a4d4547cc20b2a154787823125b82f5e385
dotlink remote/main             85ceccc1088e201c98c994a46a68834440eeab32
release/0.17                    576d0a1a3fe0a5522a02d51f1d0598c3ddc160c2 = v0.17.9
dotlink AW pin                  20a63a4d4547cc20b2a154787823125b82f5e385
```

The Phase-1/2 and Phase-3 line through 4ddeed8 was pushed and independently
verified on 2026-11-25. The eight subsequent implementation checkpoints through
`2b4fac33d8345f284ecfd3e0585f332c72037dc6` (Enforce trusted minimum Process
containment before launch) remain local. The interrupted validation job completed
successfully; exact parent, signature and clean owned paths were independently
revalidated at the comprehensive handoff. Store schema v60, Git recovery v4.
Phase-1 completion is
`7f4724f942e4d90a6eaaca77af6c528b37a2262d` (`Expose Agent state RPCs`). Phase 2 began at
`14b53872236d2af262d24a2ad9529c4b652c2756` (`Start Event projection foundation`) and closes at
`e0c6bb3184bf87fc1bb2186ddc7f5ffb97a39c96` (`Cut over Event delivery ownership`). Phase 3 starts at
`184ea6b05643c49d34a7f3bfdbfed86f26753162` (`Establish SourceDriver recovery contracts`). The
intermediate private EventScan/source/read/wake/Project/subscription/EventInput/disclosure/custom-publication/
model-tool/Handler/universe checkpoints remain in Git history. The latest verified
remote main and local tracking ref agreed at 4ddeed8 before the v60 work.

Pinned qualification is green: ordinary all-target/all-feature build, shell **86/86**, Graph
**13/13**, real queued Spawn-Lane cancellation, pre-spawn timeout/no-Process projection, canonical
spawn refusal, strict Clippy, fmt and diff-check. Real Bubblewrap worker-retirement and
Windows-native qualification remain explicitly deferred evidence, not claimed green.

Phase 1 has advanced well beyond the initial StoreScope cut. One private `StoreScope` still reuses
existing `store_id + restore_generation`, and transparent `StorePos(u64)` carries store-local
`commit_log.seq` ordering without becoming a global clock. Schema v38 makes
`agent_state_current + agent_acl_current` authoritative for Agent envelope/ACL state; schema v39 adds
the Domain principal/group owner; schema v40 adds immutable HistorySpan/Base/Grant + the persistent
DisclosureManifest DAG. Agent-facing Jobs/wake/history authority now uses the full Agent ACL owner,
not Session participation.

`agent_state_current` owns frozen canonical handles/backing Session+branch, owner, title, Agent-local
`rev`/`acl_rev`, lifecycle/admission, immutable delegation parent lineage and history/Sandbox
pointers. Migration seeded the initial rev from the exact legacy `MAX(audit.seq)+1` bridge; after
activation only Agent-owned mutations advance it. Turn admission/result/attachment, accepted Input,
Applied Actor Control, direct child/close/recovery and exact title/ACL mutations use that owner.
Reads, Process output, cursor reads and group-membership churn do not manufacture Agent rev.

Agent access is now the full seven-permission allow-only model
`view/contribute/submit/control/derive/share/manage`, with owner rights UNION direct user grant UNION
matching active group grants. Group/security changes fence the opaque `access_generation` without
Agent-rev fanout. Wake receipts and history cursors bind to that generation; mixed exposure remains a
candidate projection followed by current authoritative access recheck. Legacy Session title and
participation are backing compatibility only, not Agent revision/access truth.

Schema **v39** now owns the Domain principal namespace and v1 groups. `domain_principals` enforces
one `(domain, handle)` namespace across user/group kinds; existing stable `usr_*` handles are
backfilled from Domain membership, Agent ownership and direct Agent ACLs without renaming canonical
Agent refs. Domain-membership inserts register user principals at the database boundary, while group
membership/direct Agent grants can register authenticated non-member users on demand. Authentication
status/security epochs remain owned by `users`; principal registration never becomes a second login
or security owner.

`principal_groups` + `principal_group_members` implement the sealed simple group model: one owning
user, no nested groups, server-minted immutable handle, mutable presentation name, complete-set
membership replacement under one monotonic group rev, bounded management reads/listing and tombstone
deletion. Delete refuses current Agent ownership/ACL references; historical identity is retained and
handles are never reused. Group create/edit/delete publish immutable principal facts, but membership
changes deliberately do **not** fan out Agent writes or revisions. The minimal `domain_principal(s)`
snapshot exposes principal kind/status/display identity without leaking a group roster.

Group-aware Agent access now uses the **full seven-permission** owner model without another schema
migration. `AgentPermissions` covers `view/contribute/submit/control/derive/share/manage`; owner
rights UNION direct user grant UNION every active matching group grant are resolved by one bounded
`agent_owner::authorize_permission` path. Existing Jobs five-action callers are a zero-policy adapter
over that same function. Group-owned Agents remain authorized through exact live membership. The hot
query streams at most 512 ordered ACL dependencies rather than building a heap-side grant map.

Every successful authorization returns the caller's full effective permission set plus one opaque
32-byte `access_generation` derived from the exact Agent + actor, Agent `acl_rev`, active user security
epoch, owner kind/handle, direct/group grant revisions, exact group handles/revs and all seven
effective permission bits. The generation digest moved to v2 for the expanded permission vocabulary;
it remains an observation/security fence, never an Agent mutation fence. Group membership/name edits
advance only group rev and never Agent rev/acl_rev.

`agent_access_list` is the bounded management snapshot: canonical owner principal, direct user/group
ACL rows, Agent `rev`, `acl_rev`, caller effective permissions and `access_generation`, without group
roster expansion. `agent_access_set` resolves one canonical `/d:/i:` principal through the v39
registry, replaces/removes its complete seven-permission grant under Agent-rev CAS, and advances
`acl_rev + rev` exactly once. Stored non-view permissions still require explicit `view`; owner ACL
rows remain forbidden. The previous direct-user/group five-permission setters are now thin identity
adapters into this canonical path; their duplicate ACL SQL/policy path is gone.

Agent history cursors and wake v3 authority continue to bind to `access_generation`; because the
seven-bit set participates in that generation, derive/share or group/security changes fence old
security observations without manufacturing Agent revisions. Mixed Agent/finite-Job candidate SQL
remains group-aware before exact row-level authorization.

Schema **v40** now installs the immutable history/disclosure owner lazily, with no eager Session
rewrite. `history_spans` retain exact backing Session/branch/root/head boundaries plus raw immutable
node-content/provenance digests; `history_bases` structurally compose inherited foreign prefix + one
complete local branch tail and retain total/next Turn coordinates. Re-sealing a branch now skips any
same-branch base layers before choosing the inherited parent, so repeated seals/compactions replace
rather than duplicate that local tail. `history_grants` + normalized disclosed-principal rows are now
actively used by ACL audience expansion and exact-history Agent/settled-Turn fork construction.

`DisclosureManifest` is represented as a persistent content-addressed bounded-fanout DAG rather
than flattened JSON: immutable authority roots, leaf entries and branch child links use SHA-256
content identities; 64-way nodes structurally share prior roots. Current legacy provenance extraction
conservatively captures transitive `node_dependencies` as exact source-node facts + stable legacy
Session authority roots, and materialized facts as exact fact hashes + materialization-policy roots.
The per-seal extraction bound is 16,384 inputs and fails safely rather than flattening an unbounded
closure. Parent/local manifest composition reuses the existing parent root and adds the local root;
future authorization traversal can deduplicate repeated authority roots without rewriting history.

Lazy sealing is a production path: successful exact-branch `checkpoint` sealing happens in the same
SQLite transaction after the new checkpoint head is established. Seal keys memoize exact boundaries;
sealing emits no Agent change and never advances Agent `rev`. HistoryBase content identity includes
local fact content, provenance and manifest identity, so identical bytes under different protected
provenance cannot alias.

A genuinely new ACL viewer on an Agent with committed/inherited history now goes through v40
HistoryGrant expansion in the **same ACL transaction**. The caller must hold current Agent `share`;
the exact current history boundary is sealed; the manifest's deduplicated authority roots are walked
under bounded work; already-disclosed user/group principal identities are preserved; and a new
immutable superseding HistoryGrant is minted before the single ACL rev bump. Re-adding a principal
already present in the current immutable grant does not require `share`, because that history was
already factually disclosed. Narrow/removal never rewrites old grants. Legacy-Session authority roots
allow expansion only when the target already has source visibility or the acting source owner may
share non-private content. Materialized external-policy roots still fail closed because no reviewed
principal-level source-share contract exists yet.

Exact-history **Agent-ref** destination construction is now live as one lower Store primitive:
`create_agent_from_agent_history(..., access=private|inherit)`. It requires current source `derive`,
seals the source Agent's exact latest committed boundary, validates the v40 disclosure closure, and
creates the destination Session/Agent + HistoryGrant + ACL + Turn cursor in one transaction. The new
Agent stays in the source Project with its Project owner in this cut, while the caller supplies the
new execution binding explicitly; history ancestry therefore does not copy Sandbox/source state.

The destination is a physically fresh Session containing only its own root node. Its Agent points at
the shared immutable HistoryBase/HistoryGrant, `sessions.next_turn` starts at the inherited base's
`next_turn`, and ordinary `history_in`/activation now render `flatten(inherited HistoryBase spans) +
destination-local projected tail` through the existing context renderer. Every inherited backing node
is re-hashed against the immutable digest recorded in its span before projection. `inherit` copies
source direct user/group ACL rows as fresh destination-owned rows with grant rev 1; `private` carries
only the canonical owner. The source and destination ACLs then evolve independently while shared
group principals remain live references.

An active source Agent is handled exactly: because Turn admission moves the branch head to an
unresolved prompt, the constructor reads the active run's durable `produced_from_head` + `turn_id` and
seals that prior committed boundary. Thus a fork created during Turn N inherits only through N-1 and
starts its first divergent Turn at N. No active run, prompt, staged input, Process/Graph object, watch,
or source Agent revision is inherited. Re-sealing uses the same content-addressed HistoryBase rows.

Fork disclosure validation preserves immutable prior disclosure: for a principal already covered by
the source's current HistoryGrant, previously granted legacy authority roots are not reauthorized;
new roots are. Materialized/external roots remain fail-closed on every new destination because their
revocable source-equivalent share contract is still not implemented. Destination HistoryGrants start
a fresh lineage (`supersedes=NULL`); source grants are evidence only, never the destination's mutable
security owner.

Exact-history selector resolution and the model constructor adapter are now live over the same lower
owner. The canonical Store-side host adapter is `create_agent_from_history_ref`: it accepts only an
absolute canonical Agent ref or settled Turn ref, reuses the shared destination publication helper,
and therefore keeps one disclosure/HistoryGrant/ACL/publication path. A settled Turn selector resolves
an exact attached local result when present, otherwise walks the structurally shared HistoryBase chain
to the inherited immutable Turn fact. Canonical decimal Turn handles are enforced; active/unsettled
Turns fail closed rather than falling back to the mutable Agent head.

Model `agent(task,...,from?)` now accepts contextual Agent/Turn refs through the existing
`ExecutionRef` grammar. The caller surface resolves `.`/relative/parent context to one absolute ref,
requires the model-selected source to remain in the current Project, and passes only that canonical
ref into the durable child-allocation transaction. Source `derive`, exact boundary selection and
HistoryGrant disclosure are rechecked by the Store before child publication. The fresh child Session
is created first inside that transaction and history is attached before the existing subagent/replay
facts commit, so a disclosure failure leaves no half-published child.

Constructor replay identity is semantic: canonical `from` is part of the fingerprint, so `from="."`
and the equivalent absolute ref replay the same committed child. Requests with no `from` deliberately
retain the pre-feature fingerprint JSON shape byte-for-byte, preserving previously committed Agent
constructor replay across upgrade. Policy/operation delegates continue to pass no history source.

The first external host Agent **state-shell** cut is now live locally over the existing owners; it does
not create another Agent/Session/Project/Sandbox owner or publication path. `agent_host` provides
project-scoped row-authorized `agent.list`, authoritative `agent.get`, title-only `agent.edit`,
`agent.admission`, canonical-ref `agent.access.list/set` adapters, and the lower close-request seam.
The host create request keeps trusted context separate from caller fields: the host supplies the
current Project/current Agent and already-resolved execution `SessionBinding`; `from` resolves to the
existing canonical Agent/settled-Turn history owner; Project defaults to source/current; and
`private|inherit|custom` access is installed inside the **same immediate construction transaction**.
The history constructor was factored only into an in-transaction helper so both its existing public
adapter and the host shell use the same source-resolution, disclosure, destination creation and
history-attachment path. Custom initial ACL rows use the existing disclosure-expansion owner before
publication rather than publishing private and widening afterward.

The Agent admission state is now a real execution gate, not presentation-only state:
`actor_input_prepare` checks authoritative Agent lifecycle/admission under the same writer transaction
before allocating a future Input fact, then retains the existing model-pause gate. Holding admission
therefore lets the current Turn settle while refusing future Turn admission. Close-request atomically
moves lifecycle to `closing`/admission to `held`; `agent.admission` cannot reopen a closing/closed
Agent. The currently exposed `agent_request_close` is deliberately only the **lower host seam**.
The existing stable-Agent runtime close primitive is now stronger and reusable: one shared
`LiveAgentControl` owns the close bit plus the currently active `CancellationToken`; every stable Turn
registers that token only for its execution interval, and close cancels it before queue/worker
settlement. Background construction arms cancellation before the constructor handoff can return, so a
close racing the first paid Turn cannot fall into the old wait-for-provider-completion gap. Repeated
close uses the same level-triggered close state and does not enqueue duplicate close commands. There is
still no second runtime/control owner or background cancellation task.

Recipient subscription retirement is now also owned by the close transaction without introducing the
Phase-2 Event engine. `SourceEventBook::retire_recipient` removes one receiver without needing the old
opaque admission token; the Store close seam applies it across the existing legacy source books, drops
already-pending deliveries to that receiver, deletes its durable wake admission, and advances each
affected source Agent revision **once** even when both root and Turn sources changed. This is deliberately
a cold close-path scan over the transitional JSON books rather than a new schema/index that Phase 2
would immediately replace. Delegated/model close performs the same retirement (including replay repair)
and evicts matching in-memory wake admissions before signalling the live worker.

Finite Job ownership now has the missing reusable lifecycle seam too, without moving Job facts out of
`JobManager`. `JobRuntime::close_owner` fences new finite-work admission for one exact Agent Session,
requests ordinary factual cancellation through the existing `JobHost`/`JobManager` for every live
runner, signals those exact runner tokens, waits for runner quiescence, and returns success only when
`JobManager::has_nonterminal_jobs()` proves there is no journal ambiguity, in-flight transition or live
writer. Unresolved work returns conflict rather than manufacturing terminality. Tool configuration now
has a host-facing `configure_with_runtime` variant that returns the **same Arc<JobRuntime>** installed
into the Agent builder, so root/stable lifecycle composition can retain the real finite-work owner
without constructing a parallel runtime. The old `configure`/`configure_with_toolset` APIs and the
ToolMode::Off zero-runtime fast path are unchanged for existing callers.

Stable-Agent close now composes that exact finite-work owner before terminal settlement. Child tool
configuration uses `configure_with_runtime`; the resulting `Prepared` retains the same `Arc<JobRuntime>`
already installed into the Agent builder. Once the active Turn has been cancelled/settled and queued
future Inputs are deleted, stable close awaits `JobRuntime::close_owner`; only a proven-quiescent result
may proceed to the existing atomic `settle_agent_job` / Agent `closed` transition and live-owner removal.
If finite work remains unresolved, the Agent stays `closing`, its worker/router owner remains available
for inspection/reconciliation, and no terminal fact is fabricated. Close signalling now has one tiny
`close_queued` bit solely to serialize close attempts: duplicate requests while one attempt is in flight
do not enqueue duplicates, while a failed attempt clears that bit so a later authenticated close can
retry after reconciliation. This does not add lifecycle authority; `closing` remains durable Store state.

Full SPEC `agent.close` therefore now has complete stable-child terminal composition. Root/default
close now also has its two missing lower factual seams. `actor_owner::Service::cancel_active_turn_for_agent_close`
is a trusted-host lifecycle operation, not a model Tool: it binds replay identity to the durable Agent
close revision plus exact admitted Turn/Input, reuses the existing Actor Control Prepared ->
Applied/Unknown owner, and returns `None` only when both the live owner and durable branch prove no
active Turn. `SessionStore::agent_finish_close` is the matching terminal Store seam: it accepts only a
previously requested `closing` Agent, rechecks under one writer transaction that no journaled Turn is
running, advances once to `closed`, and is idempotent thereafter. It intentionally knows nothing about
finite Jobs; the outer host must prove `JobRuntime::close_owner` first. Root/native Host now retains the
exact configured `Arc<JobRuntime>` through the opt-in runtime-returning construction path and one
transport-neutral `RootAgentClose` composes the existing owners in order: durable close request + pending
queue retirement, exact current-Turn cancel/withdrawal, finite-work close, factual Turn quiescence,
terminal Store close, then live-router retirement. It owns no second lifecycle state.

Taskless host-created Agents now have the missing reconstructible live-runtime activation path without
changing publication semantics. `HostAgentActivation` accepts only an already-published canonical Agent
root, derives the authoritative child Session owner/binding/history, rebuilds the exact trusted provider
selection + tool envelope, registers the normal Actor owner/Router wake, and starts one long-lived worker
for future queued Turns. Activation returns a bounded `ActivatedHostAgent` handle and is post-publication
cache/runtime state only; it cannot construct an Agent or bypass Store authority. The wake/close/current-
Turn cancellation primitive is now shared with stable model-created Agents through one reusable
`LiveAgentControl` / `LiveAgentWakeHandle` / `live_agent_channel` implementation rather than parallel
copies.

Task-bearing host construction now satisfies the sealed publication invariant rather than queueing after
publication. The host constructor pre-mints exact child Session/root/branch IDs, durably claims a compact
`agent.create.preparation` receipt on the bound current Agent, then writes the initial task into the
existing encrypted SecretStore queue custody under an opaque operation-owned ref. The receipt contains
only normalized semantic fingerprint, candidate IDs, task digest, queue ID and opaque custody ref—never
task plaintext. The final single `BEGIN IMMEDIATE` publication transaction revalidates Project/history/
ACL authority, creates/forks the Agent using those candidate IDs, appends the ordinary Pending Actor queue
fact, emits `agent.created`, and transitions the same preparation receipt `Prepared -> Applied` with the
canonical Agent ref. That commit is the only public linearization point. Definitive precommit failure
cleans the unique custody blob and consumes the receipt as `Rejected`; uncertain custody/publication keeps
exact recovery identity as `Unknown` and never automatically retries. Exact Applied replay returns the
same Agent; changed semantics under the same request ID are denied. No constructor table, second replay
ledger or public `preparing` Agent lifecycle was added.

`HostAgentActivation` now performs one ordinary wake only after its worker reports ready. Therefore an
atomically published initial Pending task (or another restart-recoverable Pending input) is claimed by the
normal queue/Actor owner after publication; Claimed/Accepted ambiguity is still non-replayable. A focused
end-to-end regression proves task-bearing Store create -> activation -> exactly one provider Turn ->
authoritative history advance -> normal close.

Native/public `agent.create` composition is now complete for the current Phase-1 destination policy.
`configured_provider_selection_for_actor` rebuilds the trusted current profile under the destination
Project's canonical stable-user principal instead of rewriting the caller's selected identity. Local and
OAuth profiles therefore create a fresh owner-only personal `AccountDescriptor` whose actor/owner/payer is
that stable principal; OAuth connector lookup reuses the Store's same-stable-user ownership proof. An
explicit persisted server account still passes its existing Store grant/version/provider-kind checks and
is selected for the stable child actor. The RPC cannot supply provider/model/account/execution fields.

The Agent Router now supports exact-actor facades over one structurally shared live-owner/wake/revision
registry through `Router::for_actor`. The local root alias and canonical stable child principal therefore
address the same Agent graph without copying live state or weakening exact ToolContext actor checks.
`HostAgentActivation` first performs an authorized binding lookup plus a cheap `has_live_owner` replay
fast path, then uses atomic register-if-absent as the race fence; exact create replay never replaces or
spawns a second worker. `HostAgentCreator` owns only composition: Store create/replay with the stable host
request ID, then idempotent activation.

Native Host retains one lazy `StdioAgentCreatePort` alongside the existing close owner. Stdio now exposes
`agent_create` concurrently with a running root Turn and accepts exactly the sealed fields `from`,
`project`, `title`, `task`, `access`, and `sandbox`; the authenticated RPC frame ID is the durable create
request identity. Provider/model/credential/execution authority is captured from trusted Host state only.
Explicit `--account` has the same precedence as root prompt dispatch; otherwise current local/OAuth
profile policy is used. A frame containing an authority-bearing extra field such as `provider` is rejected
before the create port executes.

Logical Sandbox ownership and Agent binding are now real Phase-1 state rather than an implied execution
binding. Schema v41 adds one minimal `sandboxes_current` owner whose `sandbox_id` is the canonical
`/d:/i:/p:/s:` ref itself. It owns only Project identity, immutable logical execution layout
(`working_directory` + `tool_root` + digest), optional parent ref, `rev`, and `open|closed` lifecycle.
It does **not** prebuild SourceBindings, SandboxGrant policy, mount/network/device realization, Vault
rights or Process lifetime. Those remain separate later owners, and frozen dotlink 017 sandbox/mount work
is untouched.

The v40 -> v41 migration transactionally binds every existing authoritative Agent. Exact Project+layout
peers share one Sandbox, the first Project layout gets `/s:0`, and distinct mutable layouts never collapse.
The generic Agent constructor auto-binds only when the v41 table exists, so older v38-v40 migrations remain
valid; v41 then seeds the historical rows. New constructors after v41 always get a logical Sandbox. Store
now exposes reusable `sandbox_get`, bounded `sandbox_list`, trusted-layout `sandbox_create_fresh`, and
idempotent `sandbox_close`; close refuses while any `open|closing` Agent is still bound. Derived
`sandbox.create(from=...)` remains intentionally unimplemented until the SourceDriver/checkpoint owner can
preserve required source state correctly.

Agent Sandbox selection is immutable at creation. `HostAgentCreator` captures the current root Agent's
already-authoritative Sandbox ref as trusted `sandbox=auto` policy. `agent.create` may instead name an
explicit Sandbox ref, but Store revalidates that it is open, belongs to the **exact destination Project**,
and has the exact trusted execution layout. The choice is written inside the Agent publication transaction
without an Agent rev bump and there is still no `agent.sandbox.set`/rebind path. History ancestry never
selects or grants a Sandbox. Binding the Sandbox grants no new tool/source/network/device authority.

Native/stdio Sandbox observation/lifecycle is now exposed through one current-Project-bound
`SandboxPort`. `sandbox_list(project?,limit?,cursor?)`, `sandbox_get(ref,include?)` and
`sandbox_close(ref,rev?)` run on the concurrent reader lane like Agent lifecycle operations. The port
accepts no layout/mount/network/device/provider authority fields, defaults list to the trusted current
Project, refuses cross-Project refs, and projects only public logical Sandbox identity/rev/lifecycle/
parent data. `include=["sources"]` truthfully returns an empty bounded source list until Phase 3 installs
SourceBindings. Pagination remains a bounded non-authority continuation over the Store's exact Project-
bound list order; no Phase-4 cursor framework was pulled forward merely for this surface.

`sandbox_create` is intentionally advertised unavailable. A tempting resource-row-local replay receipt
was reviewed and rejected before commit: real fresh/derived Sandbox creation requires filesystem/source
materialization, so the sealed Prepared claim must exist **before** that external effect and cannot live
only on a not-yet-public Sandbox row. Exposing the current lower `sandbox_create_fresh` would also falsely
promise an isolated mutable environment while SandboxDriver/SourceDriver realization does not exist.
Public create therefore remains Phase-3 work using the shared Prepared + SourceDriver/checkpoint path;
we did not add temporary v42 schema/replay machinery that would immediately become wrong.

Host `agent.close` now routes non-current live Agents as well as the current root without adding another
lifecycle owner. One `HostAgentClose` keeps the retained `RootAgentClose` for `.`/the exact current root;
other canonical Agent roots first pass a read-only Store `control` + optional-revision preflight (so live
runtime topology is never disclosed to a view-only caller), then require an existing shared-Router live
close controller. The final Store `agent_request_close` transaction revalidates authority/revision and
atomically publishes `closing/held` + recipient retirement before the existing live worker is signalled.
Host-created workers replay through `RootAgentClose`; delegated workers use their existing factual
`settle_agent_job` path. The host router does not classify or duplicate those runtimes. A controller race
after the durable request surfaces explicit conflict and leaves inspectable `closing` state rather than
fabricating terminal success. Already-closed replay still reauthorizes `control` and is idempotent.

Cross-Project host `agent.create` redirect is now implemented for the current native/public trust model.
The destination Project is reauthorized before preparation claim, at preparation commit, and at final
publication. Its `i:` principal must be the authenticated caller's canonical stable user (raw `project=`
can never impersonate another principal), that user must have active destination Domain membership, and
the destination Workspace must have the current writer. Fresh and exact-history construction use the same
existing Agent publication owners. Redirected history requires source `share` in addition to `derive`;
the lower destination-aware history core rechecks that invariant in the final transaction and validates
the destination owner plus inherited/custom audience against the existing disclosure manifest closure.
Same-Project model/history constructors retain their old source-Project default unchanged.

Because truthful Sandbox materialization is intentionally Phase 3, any destination Project different from
the current host Project requires an **explicit open Sandbox in that destination Project**. `sandbox=auto`
redirect fails with conflict rather than pretending the current Sandbox is portable or creating another
logical ID over the same mutable environment. The existing task-bearing Prepared receipt already
fingerprints Project + Sandbox, so redirected task create/replay needs no second replay owner. Native host
activation continues under the same stable user principal and therefore needs no identity rewrite.

Schema **v42** now installs the mutable host-staged Agent input-plan owner without reusing runtime
`ActorQueue` facts as drafts. Every authoritative Agent has one `agent_input_plans` row with independent
`inputs_rev`; staged items use opaque `q:` IDs, bounded sparse integer ordering, immutable creator/source
provenance, mutable last-editor metadata, exact followup/steer/interrupt Turn intent and encrypted
SecretStore payload custody. There is no per-item revision or second history/journal owner. New Agents are
seeded through the generic Agent constructor only when v42 exists; the v41->v42 migration seeds all
existing Agents at `inputs_rev=1`.

The lower staged owner currently implements `list/add/edit/delete/reorder`. `view` reads the plan;
followups require `contribute`; steer/interrupt drafts require `control`; editing/deleting another stable
user's draft additionally requires `manage`. Blind append may omit `inputs_rev`, while relative insertion,
edit and delete use the one plan CAS. Steer/interrupt intent must name the exact current active Turn;
followup `after` must name an already-known Turn. Successful mutations advance `inputs_rev` exactly once,
emit immutable `agent.changed {aspect:"inputs", inputs_rev}` in the same transaction, and deliberately do
**not** advance Agent `rev`. Once Agent lifecycle leaves `open`, list remains readable while draft mutation
freezes. Payload text is never written into audit/commit-log rows.

Schema **v43** adds one compact durable replay owner for staged-input mutations, keyed by authenticated
stable user + host request ID with operation/fingerprint/target/state/result revision and bounded non-secret
result metadata only. It is deliberately one table for add/edit/delete/send, not per-method ledgers.
`add/edit/delete/send` now all consume that same owner: exact request replay is checked before new
SecretStore custody, same identity with changed semantics conflicts, and fresh pure draft mutations commit
the mutation + Applied replay receipt in one transaction. Only Send uses Prepared/Rejected/Unknown because
it crosses the live Runtime boundary.

Atomic staged **Send is now complete internally** through one transport-neutral `HostAgentInputs`
coordinator. Store first authorizes and fingerprints the complete selected set before any Router topology
lookup. Followups require `submit`; steer/interrupt require `control`; other users' drafts additionally
require `manage`; lifecycle/input-plan revision and exact Turn targets are rechecked. The existing Runtime
allows one pending same-Turn authority update, so one Send may contain any number of followups plus at most
one steer/interrupt; a selection with multiple controls conflicts atomically and leaves every draft staged.

For a control item, the v43 mutation receipt enters `Prepared` before the existing `AuthoritySteer`
preparation; the already-live `actor_owner::Service` stages the exact pending segment but owns no policy or
new durable state. The final SQLite transaction revalidates the whole plan, accepts that exact control
segment through the existing authority owner, publishes every selected followup through existing
`ActorQueue` prepared custody, removes all selected drafts, advances `inputs_rev` once, advances Agent
`rev` once, emits `agent.changed {aspect:"inputs"}`, and transitions the replay receipt to Applied. A
precommit failure withdraws the exact live segment and rejects the Prepared control; uncertain withdrawal
marks both owners Unknown and forbids blind retry. Followup-only Send needs no external Prepared phase and
publishes its Applied replay receipt in the same final transaction. Existing staged SecretStore custody is
transferred directly to ActorQueue for followups; only a control draft's original staged blob is retired
after commit because AuthoritySteer owns its own prepared encrypted copy.

The public/native host now exposes all five staged-input methods together through one concurrent
`AgentInputsPort`: `agent_inputs_list`, `agent_inputs_add`, `agent_inputs_edit`, `agent_inputs_delete`, and
`agent_inputs_send`. The RPC frame ID is the sole durable mutation identity for add/edit/delete/send; there
is no request-id field in method JSON. Strict top-level field whitelists reject provider/model/Sandbox/tool
or other authority-bearing extras before dispatch. Item/intent bodies reuse the typed Store structs with
unknown-field denial, refs default to `.`, non-current targets require canonical Agent refs, edit/delete/send
require a positive observed `inputs_rev`, and omitted Send IDs mean all staged items. The operations run on
the concurrent reader lane so exact active-Turn steer/interrupt can be submitted while the provider Turn is
in flight; only Send consults Router/live Runtime.

The host-created Agent regression proves staged followup -> atomic Send -> existing queue wake -> one
second Turn, Agent-rev advancement, and exact same-request Send replay with no duplicate execution. Existing
same-Turn steer and interrupt custody/AuthoritySegment regressions remain green after factoring the
crate-private transactional accept helper. The consolidated v43 Store regression now also proves durable
add/edit/delete replay is a no-op and changed semantics under the same host request identity conflict.
The strict headless regression advertises all five capabilities together, dispatches a valid list once and
rejects an authority-bearing extra field before the port.

Committed history provenance now has one authoritative projection rather than copied fields on every hot
record. `TurnFactProvenance {original_agent, original_turn, actor, created_at}` is reconstructed in batches
from the existing v40 structural history owner: inherited spans reuse their immutable `source_agent_ref` +
verified backing nodes, while current local continuation uses the authoritative current Agent ref + branch
ancestry. The inherited-span verifier is shared with effective-history projection, so provenance reads do
not create a second history walker, table or lazy-seal write. Conflicting duplicate Turn attribution fails
closed.

Explicit `jobs_read` history records now attach that same provenance envelope to message, assistant result
and redacted tool-call records. Natural/latest result reads return before the provenance lookup and preserve
the old plain-content path, so model/default ergonomics and prefix/cache semantics do not change. Tool and
model invocation structs themselves remain untouched: their factual lineage stays inside the immutable
TurnJournal and inherits the Turn envelope. Exact source/fork/refork tests prove inherited Turn provenance
remains byte-for-byte original rather than being re-authored under the destination Agent.

New model-settlement commit evidence (`llm.attempt_settled`) now also carries canonical `agent_ref` + exact
`turn` alongside retained internal Session/branch/run locators. The commit actor remains the real initiating
`InvocationIdentity.actor`. Session IDs stay valid private audit locators but are no longer the only public
provenance referent.

Finite Process/Job provenance now follows the same owner-local rule rather than introducing a generic
provenance service. Finite Job admission already owns immutable `TaskIdentity`; the adapter projects
`FiniteJobProvenance {canonical_job_ref, original_agent_ref, original_turn, initiating_actor}` directly from
that identity plus the bound Agent. The Store's immutable `job.exposure.reserved` commit now persists the
same canonical provenance. Publish/release re-read that original reservation and refuse to rewrite the
initiating actor. Older reservation events remain readable because missing provenance is conservatively
derived from the typed canonical Agent/Turn/Job ref plus the original commit actor. The hot
`job_exposure_current` projection gains no columns or scans.

Finite public status/control receipts (`jobs_list`, `jobs_get`, `jobs_ack`, successful finite `jobs_send`
and `jobs_cancel`) append one bounded canonical provenance envelope only after the typed factual receipt has
been rendered. If that envelope cannot fit the existing result budget, the receipt fails rather than
silently dropping attribution. Raw `jobs_read` stdout/stderr/result bytes remain raw bytes. `ProcessTerminal`
and `aw-process` remain Agent-agnostic exactly as sealed; no lifecycle/runtime ownership moved upward or
downward.

The existing model-requested Process control owner now freezes
`ModelProcessProvenance {canonical_agent_ref, original_turn, initiating_actor}` at Prepared after its exact
active-Turn + original-Input checks. Applied/Rejected/Unknown/Inspected facts structurally retain it. The
reduced model-facing close-stdin/terminate receipts expose only that canonical Agent/Turn/actor attribution
alongside their existing safe fact/handle/state fields; PID/program/argv/env/output/private Session IDs stay
out of the receipt.

The Phase-1 Agent exposure/index boundary is now normalized to the authoritative owner. `agent_state_current`
already has the exact project/list indexes needed for `agent.list`; `job_exposure_current` remains the
separate rebuildable mixed Agent/finite-Job lookup/list projection. Owner-locked `SessionStore::open()` now
performs a cheap exact comparison after schema activation. When Agent exposure rows are missing/stale it
rebuilds **only** those rows from `agent_state_current`, deriving each original publication position from
its immutable `session.created`/`branch.created` commit evidence. It emits no synthetic event/audit, never
changes Agent rev/lifecycle/title/lineage, and leaves finite Job rows untouched. Trusted-local direct mode
still never migrates/repairs. The old `repair_missing_agent_exposures` path is explicitly pre-v38 migration
compatibility only.

The final concrete Phase-1 host gap is now closed. One concurrent **`AgentStatePort`** exposes the
already-authoritative Store operations `agent.list`, `agent.get`, `agent.edit`, `agent.admission`,
`agent.access.list` and `agent.access.set`. The headless transport rejects unknown/authority-bearing
fields before port dispatch; the port accepts only current `.` or canonical Agent roots, keeps list/get/
access-list as pure Store reads, and delegates title/admission/ACL mutations directly to their existing
owners. No Agent state table, ACL owner, replay ledger, constructor or authority field was added.

A fresh SPEC §28 audit after this cut finds no remaining **Phase-1** owner/surface gap. Current/non-current
`agent.close`, native/public same-user cross-Project `agent.create`, all five `agent.inputs.*` methods,
logical Sandbox identity/binding plus native list/get/close, immutable history/provenance, finite Job/Process
provenance and authoritative Agent exposure normalization are all present. The still-later §28 pieces remain
in their sealed owning phases rather than being pulled forward: Vault bindings and physical/fresh Sandbox
materialization are Phase 3; generic Event provenance/cutover is Phase 2; View/Extension enrichment and
later Jobs traversal/high-water work remain in their planned phases. Trusted delegation into another
principal's Project remains a separate future host-policy capability and is not smuggled through raw
Project fields. Phase 1 is therefore **COMPLETE locally**.

Phase 2 has now started with the minimum trustworthy scan foundation rather than a temporary direct
`commit_log` reader. Store schema **v44** adds one rebuildable `event_projection_index` plus one
StoreScope-bound `event_projection_state` safe watermark. `commit_log` remains the sole immutable
Event/fact history owner. Pre-v44 rows remain explicit non-DL-200 Events; newly authored rows are Events only
when their v4 commit payload carries the reserved DL-200 Event marker. The existing commit writer projects
that marker in the same transaction and advances the contiguous watermark for every commit row, including
non-Events. Event-marked writes are refused from autocommit so Event truth cannot publish without its
projection boundary.

Canonical concrete Event-subject syntax now lives once in `aw-tools::event_subject`: typed hierarchy is
strict, literal handle `.` round-trips through uppercase `%2E`, malformed/noncanonical escapes fail
closed, and custom `#name` grammar is bounded. Parsing avoids a token-vector allocation. The Store
projection retains canonical subject/source plus parsed source columns for later source-first authorization.
Healthy Store open checks projection scope/watermark/dirty state in O(1); projection-local SQLite triggers
mark any out-of-band insert/update/delete dirty, and owner open rebuilds from immutable `commit_log`,
advancing only the projection generation and never manufacturing Event/source/resource revisions.

The one private **EventScan** boundary is now implemented over that gap-free projection. Absolute
`EventPattern` syntax lives with `EventSubject` in `aw-tools` and implements the sealed typed NATS
cardinality: typed `*` matches exactly one token of the same kind, terminal `>` matches one-or-more
trailing tokens, literal handle encoding stays canonical, and contextual expansion remains a host-edge
concern. Matching allocates nothing after pattern parse.

EventScan captures only StoreScope + projection generation. Selector-placement identity remains owned by
the caller's existing placement owner: the scanner asks a zero-cost `Current | Stale | Unknown` callback
before traversal and again before returning any candidate/progress, rather than inventing a placement-token
type. Each bounded scan examines at most 4096 projected Event rows. Proven pattern nonmatch/source denial/
deeper denial may advance private progress; any source/deeper/placement Unknown returns
`BlockedUnknown` with no progress. Dirty/rebuilt/scope-mismatched projection or changed placement returns
`Stale`. The scanner loads the immutable commit payload **only after** a matching concrete source has been
allowed, so hidden sources cannot trigger deeper payload/manifest/provider work.

Authorization callbacks are statically dispatched and return `Allow(evidence) | Deny | Unknown`.
Source evidence is passed into the deeper check, and both source + deeper preliminary evidence are retained
with an allowed candidate for the consumer's mandatory final-owner reauthorization. This permits a future
consumer to carry `()` for purely local proofs or an owned provider fence/receipt without a trait object,
global authority service or allocation on skip/blocked/end outcomes. Only the already-large visible
candidate is boxed so the result enum stays small.

Schema **v45** now splits source-local Event revision ownership out of the legacy v36 Job-only
book without cutting delivery over yet. `event_sources_current` owns exactly the concrete `source_ref`,
the first unissued `next_event_rev`, and a nullable future `delivery_cutover_rev`. The v44→v45 migration
parses every legacy `SourceEventBook`, validates its canonical source ref and seeds the generic next
revision; it does not rewrite commit-log/Event history or claim a cutover. New legacy subscriptions created
after v45 initialize their book from that same generic next revision, so coexistence cannot silently fork
the revision sequence.

The first authoritative source family now emits real DL-200 system Events. Attached Turns emit Agent-root
`result` plus exact-Turn `result + settled`; Agent terminal settlement emits root `settled`. One source
transition reserves exactly one revision in the existing authoritative transaction, and multiple names from
that transition share it. If a legacy source book exists, its committed revision is passed as an exact
expected value; any divergence aborts the transaction. Sources with no legacy subscription still emit DL-200
Events. The immutable `commit_log` row remains Event truth/id; its bounded marker carries canonical
subject, source-local revision, factual actor/Turn provenance and causal_hop=0, and v44 projects it in the
same transaction. System emission rejects custom `#` names, duplicate names, autocommit use, oversized/
deep/non-object Event data, and revision exhaustion. Metadata-only result/settled Events deliberately attach
no DisclosureManifest: section 26.5 permits source-policy-only system facts, and the existing history
manifest code has no generic current-viewer authorizer that should be repurposed into a second policy owner.

Schema **v46** adds the first durable Event read consumer. `event_read_cursors_current` stores only
opaque random cursor identity plus authenticated principal, normalized selector digest, exact Agent
placement binding, StoreScope, private position and created/last-used time. Public pages never expose
StorePos, hidden-row counts, source evidence or disclosure-manifest identity. Cursors expire after 24 hours
idle and are capped at 64 live rows per principal after opportunistic cleanup. The logical replay floor is
the sealed union of all Events from the last seven days and at least the newest 65,536 Event rows; stores
below 65,536 Events short-circuit that check without a time-floor scan.

`SessionStore::events_read_page` is the first real EventScan consumer and deliberately implements only
the placement scope that is complete today: an absolute selector wholly rooted at one **exact Agent**.
`EventPattern::exact_agent_ref` extracts that root syntactically; wildcard Domain/Principal/Project/Agent
selectors fail closed rather than pretending this Store is globally complete. `after=Now` requires current
Agent `view`, captures the projection's current safe watermark, and returns an empty page with an opaque
cursor. Cursor reads bind principal + selector + StoreId/restore generation + exact Agent placement, scan
at most 4096 underlying Event rows, and return at most 256 visible Events. The current Agent owner is the
placement proof: missing/moved ownership is stale; ACL changes themselves do not stale a cursor.

For one read transaction, exact-Agent `view` evidence is resolved once and reused across the bounded
scanner because the existing `BEGIN IMMEDIATE` Store transaction makes that authority snapshot immutable;
a visible page performs one final evidence recheck before cursor progress commits. This avoids per-Event
ACL point lookups without weakening the final-owner boundary. Proven pattern nonmatch/source denial advances
only the private position. A caller whose `view` is revoked therefore skips unread matching Events without
seeing their identities; restoring `view` later does not reveal rows already skipped. Candidate payload/
manifest work still happens only after source allow. Current metadata-only result/settled Events have no
manifest and pass source policy; any future envelope carrying `disclosure_manifest` returns the
candidate-oblivious `AuthorizationUnavailable` with unchanged progress until the real manifest/provider
authorizer exists. StoreScope/projection/placement changes return `CursorStale`; idle/missing/retention
loss returns `CursorExpired`. Public Event projection revalidates immutable marker subject/revision/source
agreement and actor/Turn/causal bounds.

This removes the scanner's temporary non-test dead-code allowance: EventScan and its projection snapshot
are production-reachable through a real consumer. Exact-Agent section-26.2 waiting is now also implemented:
`SessionStore::events_read` wraps the single-attempt `events_read_page` with bounded `wait_ms=0..30000`
using one process-local `tokio::watch` generation. The receiver registers **before** the first durable read,
then follows register→recheck→await-change until one absolute deadline; every wake re-enters the same
authorized cursor read, so there is no polling loop or Event worker. Current Agent/Turn Event producers
signal only **after** their authoritative transaction commits. A timeout performs one final durable read,
covering deadline races and trusted-local commits from another process/Store instance that cannot share the
ephemeral watch. Thus cross-process wake latency may reach the caller's requested deadline, but correctness
and no-loss semantics remain entirely projection/cursor-owned rather than requiring new IPC.

The wake is deliberately store-local and coarse: any committed local Event may wake readers, which then
cheaply prove pattern/source relevance through EventScan. This avoids a per-Agent waiter registry/worker
until profiling shows a real need. The Tokio `time` feature is the only runtime addition; no background
task is created. Subagent terminal Agent Events use the same post-commit wake path.

Schema **v47** generalizes only the cursor's private placement binding: existing `agent_ref` becomes
`placement_ref` plus `placement_kind=agent|project`. Migrated exact-Agent cursors retain their existing
Agent placement-token bytes; no cursor reset is required. The first broader selector shape is deliberately
narrow and composable: exact `d:<domain>.i:<principal>.p:<workspace>.a:*` with any valid trailing Event
pattern. `EventPattern::wildcard_agent_project_ref` recognizes only that shape, so Project-level Events,
wildcard Project, wildcard Principal and wildcard Domain selectors remain fail-closed.

Project admission reuses the existing resource owners rather than adding topology state. The `p:` handle is
the Workspace ID; the Store must prove that exact Workspace is active, hosted by this Store's local Machine,
and still belongs to the selector Domain. Broad cursor creation additionally requires current active Domain
membership as a conservative discovery gate. That membership is **not** frozen into later source
authorization: every matching concrete Agent/Turn/Job/Node Event still resolves its canonical Agent root and
uses current Agent `view` authority. An ACL-only collaborator therefore keeps exact-Agent observation but
cannot broaden into Project discovery merely from one grant. Per-page source checks cache one Agent evidence
per canonical Agent ref and all visible Agent evidences are revalidated before cursor progress commits.
Missing current Agent ownership is indeterminate/AuthorizationUnavailable, never silently classified as a
proven deny. A Project cursor becomes stale if its Workspace is archived/moved away from local hosting or its
Domain is no longer active; ordinary Agent ACL changes remain visibility changes, not placement staleness.

The second real selector consumer justified one small extraction: `event_placement` now owns the shared
exact-Agent/exact-Project same-Store placement parse, admission, snapshot, stale/unknown classification and
placement token. `events.read` still owns its cursor/privacy/source authorization mechanics; the new
subscription owner reuses only placement affinity rather than duplicating it.

Schema **v48** adds `event_subscriptions_current`. The durable key is exact recipient Agent + normalized
absolute subject. Each row stores StoreScope + placement affinity, monotonic generation, private
baseline/scan positions, creating principal + host authority provenance, recipient control/manage evidence,
and state `active|lagged|disabled`. The shared immutable Event log remains the only backlog: there is no
per-subscriber Event/message table. `disabled` is a private tombstone so disable→re-enable must mint a
strictly newer generation and old in-flight admission evidence can never become valid again.

`SessionStore::events_subscribe` implements the sealed idempotent state transitions. Current recipient
`control` or `manage` is required; enable additionally requires recipient lifecycle `open` and current
selector admission through the shared same-Store placement owner. First enable commits baseline=scan at the
current safe Event projection tail in the same `BEGIN IMMEDIATE` transaction. Repeating `enabled=true`
for a current active row is a zero-write no-op preserving generation, baseline, scan and timestamps.
Disabled/lagged rows—or an active row whose stored StoreScope/placement affinity is stale—re-enable with
generation+1 and a fresh future-only baseline. Disable changes active/lagged to the disabled tombstone while
preserving generation; absent/already-disabled disable is unchanged. Generation exhaustion fails closed.

Recipient close is transactionally fenced across every current Agent close path: explicit host close,
delegated close request, direct subagent terminal close and restart recovery all disable live Event
subscriptions in the same Store transaction that changes recipient lifecycle. Management-only
`events_subscriptions_list` follows the existing canonical-key `after` paging style and exposes only
subject/generation/live state/creator/authority metadata; baseline, scan, StoreScope and placement tokens
never leave the owner. Disabled tombstones are omitted. The `lagged` owner state and explicit rebaseline
semantics exist now, but active→lagged is intentionally **not** manufactured by list/open-time mutation; the
future subscription scanner will set it when it actually proves retention or placement failure.

The third shared prerequisite extraction is similarly narrow. `event_authority` now owns the current
Agent-source visibility + immutable envelope validation used by read and subscription delivery; source
visibility remains first, and the deeper candidate step validates subject/source/marker agreement,
actor/Turn/causal bounds and the same object/4096-byte/depth-8 Event-data contract used by publication.
A retained Event carrying `disclosure_manifest` remains Unknown before any payload disclosure.
`event_retention` likewise owns only the already-sealed seven-day-or-newest-65,536 logical retention
floor, with read choosing CursorExpired and subscription choosing lagged.

Schema **v49** adds append-only `agent_event_inputs` plus the small
`event_causal_roots_current` safety projection. EventInput is a typed immutable Agent-input fact, **not**
a second pending Event queue; subscription scan position remains the only Event backlog. A deterministic
delivery identity is SHA-256 over recipient + normalized subscription subject + generation + immutable
Event.id. The admission transaction reloads the exact active subscription generation/StoreScope/placement,
revalidates the creating principal's current recipient control-or-manage ownership plus current recipient
`submit`, proves source Agent `view` before deeper Event authority, suppresses source-Agent==recipient,
revalidates the preliminary source/envelope evidence, deduplicates before budget charging, appends one
EventInput, charges the causal root exactly once and advances recipient Agent rev for the newly accepted
input. A fresh Event with no inherited root uses its existing opaque immutable Event.id as the causal root,
so no second random identity owner was introduced. The projection allows at most 256 accepted EventInputs
per root and records max observed Event hop through 16.

`SessionStore::event_subscription_deliver` is the explicit lower trusted Rust host-scheduler seam; it
creates no worker and performs no polling. It runs one bounded EventScan window (<=4096 examined,
<=256 terminal candidates) under the persisted creator/placement. Proven pattern/source denial advances
privately without EventInput work. A visible candidate enters the EventInput transaction; accepted,
deduplicated or proven-denied results may advance scan, while AuthorizationUnavailable holds at the
candidate. Proven StoreScope/placement mismatch or retention overtake marks the exact generation `lagged`
and stops retention pinning. Scan advancement and all accepted EventInputs for the sweep commit in the same
`BEGIN IMMEDIATE` transaction. The scheduler status exposes accepted/deduplicated/skipped/blocked/lagged
to trusted Rust callers; its Store position remains crate-private and is not an Events RPC field.

Schema **v50** closes the AW-owned protected-disclosure and causal-execution path without adding another
grant service or ambient causal context. `agent_event_inputs` now stores the retained disclosure manifest
and a normalized immutable audience side table. The retained manifest is the existing v40 content-addressed
DAG: each EventInput unions an `agent_source` authority root for the concrete source Agent with the Event's
transitive DisclosureManifest. The history sealer walks EventInput-originated prompt ancestry and unions
those same manifests, so cross-Agent delivery cannot discard source/share dependencies before later
history/fork audience expansion.

Reader and delivery authorization are intentionally distinct but share the same manifest graph. A reader
reauthorizes its own current principal against every root. EventInput admission snapshots the recipient
Agent's current owner + direct view ACL audience; if that audience is broader than the source Agent's current
audience the creating principal must currently hold source `share`. `agent_source` and
`legacy_session` roots are fully reauthorized with existing Agent/context owners. A current exact
materialized-policy root can authorize an individual reader through the existing federation/materialization
authority, but delivery to an entire recipient audience remains **Unknown** while AW lacks a principal-level
provider/materialized share fence; revoked/missing policy is proven denial. Unknown keeps subscription scan
at the candidate. No Event-specific grant database was added.

Causal scope also remains adjacent to existing owners. `event_subscription_deliver` now returns stable
ready EventInput IDs. `SessionHandle::bind_event_input` is a host-only one-shot next-admission hint, parallel
to the existing web/retry/route bindings. The normal `begin_sync` transaction verifies that exact immutable
EventInput belongs to the same Agent and is unbound, then records its delivery ID, causal root and parent
Event hop directly on the factual run. There is no TurnStart-wide API churn and no task-local/global causal
state. System Event emission derives descendant scope from the exact run: fresh work stays hop 0/rootless;
EventInput-derived work retains the root and increments Event hop exactly once, updating the causal
projection when that descendant Event is authored. Same-context provider retries copy root/parent-hop from
the prior run of the same logical operation while leaving the EventInput delivery ID unique to its original
admission. A parent Event at hop 16 reserves the source-local revision but suppresses a would-be hop-17
DL-200 Event, preserving source revision alignment while stopping the causal chain.

The causal owner now records exactly one non-deliverable host-visible `event.causal_exhausted` commit fact
per root, keyed by the existing causal root. It fires when the 256th EventInput is accepted or when a
hop-16 Turn attempts another Event generation. The attention fact is deliberately **not** a DL-200 Event,
so it cannot reset or recursively escape the exhausted budget. Accepted EventInputs/audience rows and causal
attention facts are database-immutable; the small causal-root row remains the replay-safe current safety
projection.

Current locally emitted result/settled Events remain metadata-only, but the protected Event path is now
real for retained/future envelopes carrying DisclosureManifest. The existing combined Event regression
proves a delivered EventInput has a 64-byte effective retained manifest and immutable audience, source owner
authorization succeeds, and after source-view revocation the same retained source manifest denies the
observer. The same accepted EventInput is bound to the recipient's actual next journaled Turn; the run
records the exact input/root/parent-hop, and its three real descendant Agent/Turn Events all retain the root
with hop **0→1**. All prior read/wait/Project/privacy/subscription checks remain green, as do the existing
history disclosure-grant and manifest-fanout regressions. Migration now exercises
v44→v45→v46→v47→v48→v49→v50. Current-schema `aw-tools + aw-store` all-target check, strict Clippy, fmt and
focused diff-check are green. The prior broad `aw-store --lib` result remains
**226 green / 4 historical stale-downgrade reds** and was not repeated.

Schema **v51** adds the final one-leaf EventTypeRegistry and custom Event publication without inventing a
temporary root registry. `aw-agent-core::registry` is one private staged mutation primitive layered directly
over the existing left-right immutable `publication` owner: stage captures one base generation, builds and
validates one complete successor exactly once, then publication performs a same-writer-lock generation CAS.
An ordinary validation/conflict error leaves the published snapshot unchanged; reader handles remain
lock-free immutable snapshots. The new publication CAS primitive is crate-private rather than a second
public registry API.

`EventTypeRegistry` is the final EventType definition owner from its first implementation. Durable identity
is `{extension local-id schema-version}`; in-process `TypeId` only binds the Rust payload type. A typed
`EventKey<T>` additionally pins the exact registration revision so removing/re-registering one definition
stales only that exact handle; unrelated EventType publications do not. Runtime
`EventTypeRegistryReader` revalidates handles against lock-free snapshots before typed publication or
decode. Qualified wire custom names are deterministically/collision-safely derived inside the ordinary
`#...` Event namespace. A raw Event may intentionally use the same subject; absence of the matching
immutable `schema` tag keeps it generic and typed decoding fails closed. No separate typed Event instance,
history or grant namespace exists.

Custom Event envelopes now carry optional `EventSchemaRef`, which is validated on retained reads, exposed
as optional public read metadata and copied into immutable EventInput facts for later typed consumers.
`SessionStore::events_publish` is the trusted Rust host form: one exact canonical open Agent, current
`control`, bounded custom `#name`/data, and a disclosure ceiling derived from the Agent's current local
head plus inherited HistoryBase/source authority. `events_publish_typed` adds exact current registry-key
revalidation and the schema tag.

`SessionHandle::publish_model_event` / `publish_typed_event` are the lower trusted-runtime model forms.
Source Agent and actor are not caller-selectable: both derive from the exact currently-running original Turn.
The v50 Turn disclosure manifest and causal run scope are reused, so model custom Events preserve protected
dependencies and inherited root/hop exactly like system Events. Successful model custom publications are
durably capped at **32 per Turn** by `event_custom_turn_counts`; causal exhaustion does not consume that
success budget. These Store methods intentionally do **not** manufacture or bypass the model
`events_publish` capability: actual model/tool exposure remains with the existing tools-adapter capability
owner and is the next thin surface.

Until explicit v36 cutover, custom publication also keeps the legacy Job-only source revision book aligned
in the same transaction through one pure transitional `advance_revision_without_delivery` primitive.
Custom Events never enter the legacy pending-delivery queue. Any revision disagreement aborts the whole
custom publication, so the next legacy/system transition cannot silently fork the source-local sequence.

Focused v51 evidence stays compact. The one-leaf registry regression proves complete staged publication,
invalid-stage revision neutrality, unrelated-definition handle stability, exact removal staleness and
remove/re-register identity renewal. The existing combined Event lifecycle regression now additionally
publishes one generic and one typed model custom Event from an EventInput-derived Turn, verifies both retain
the same causal root/hop, then publishes a raw host Event on the **same typed subject** and proves only the
schema-tagged Event decodes as `T`. It also creates a real legacy bookkeeping row first: two custom
revisions create zero legacy custom deliveries and the following system result lands at revision 3,
demonstrating pre-cutover sequence alignment. Migration now exercises
v44→v45→v46→v47→v48→v49→v50→v51. EventType **1/1**, Job Event **4/4**, Event subject **2/2**,
EventScan **1/1**, Event projection **1/1**, combined Event lifecycle **1/1**, all-target check and strict
Clippy are green. The prior broad `aw-store --lib` result remains
**226 green / 4 historical stale-downgrade reds** and was not repeated.

The model/tool surface is now a thin composition over those v48/v51 owners rather than another Event API.
`aw-tools-adapter::events` defines only the two model-visible Tools plus a host-injected `EventRouterSlot`.
The slot stores no Event state and grants nothing. `events_publish` and `events_subscribe` are ordinary
Host/Control Tool definitions, so the existing ToolPolicy + Actor Envelope machinery remains the exact
capability owner. They are intentionally not forced through the generic filesystem/Jobs
`OperationRouter`: Events have no canonical `OperationId`, and inventing one merely to satisfy adapter
plumbing would create the wrong semantic owner. A selected Event tool with no installed host router fails
closed, including ToolMode::Off.

The durable root composition reuses the existing `agent_jobs::Router` instance as the EventRouter because
that object already owns the exact Store + authenticated principal + Agent-binding resolver; it gains no
Event state. Before either model operation it proves ToolContext actor and immutable invocation actor match
the durable router principal, requires a journaled scope, and checks execution-owner canonical
Agent/session/branch **and** scope session/branch against the authoritative Store binding. Host-created
root and stable delegated Agents install the same router object into both the Jobs and Events adapter slots;
legacy one-shot children remain unchanged. The pre-existing durable top-level CLI/web Agent is composed in a
different order (Agent first, Store router after persistence load), so it uses the existing trusted
`Agent::register_host_tool` path to add those exact two definitions only when the Store-local router is
actually bound. A truly remote MCP execution-site owner leaves the Event slot empty and does not advertise
these unrouted Store-owner controls rather than falsely claiming a remote execution-site grant.

Model `events_publish` accepts only `event` + optional object `data`; the custom `#name` grammar is
validated at the adapter edge and the model cannot name another source. The router calls the Store's exact
running-Turn primitive, so actor/source/disclosure/causal provenance remain v51 facts. This pass also fixed a
v51 lower-seam bug exposed by the real integration test: obtaining a fresh `SessionHandle` by
`SessionStore::activate` during an already-running Turn correctly conflicted with the existing owner.
`SessionStore::events_publish_turn(session,branch,turn,...)` now publishes directly against that factual
active run; `SessionHandle::publish_model_event` is only a convenience delegate. No second run/Agent owner
is created.

Model `events_subscribe` has implicit recipient=current Agent and no scheduling-mode argument.
Relative `e:/t:/>` patterns resolve from the current Agent; `a:` patterns resolve from the current
Project. Absolute patterns are accepted only if the already-implemented placement can prove the selector is
an exact Agent under the current Project or current-Project `a:*`; cross-Project/Principal/Domain model
selectors fail closed for now. The normalized absolute selector is handed unchanged to the durable v48
subscription owner, which still reauthorizes concrete Event sources at delivery.

Focused adapter evidence is deliberately small: one adapter regression proves ToolMode::Off exposes exactly
the two explicitly selected Events tools only when an EventRouter is installed, both bindings are exact
trusted-Host/Control grants at the configured execution site, and the router receives the unchanged
authenticated ToolContext/current Agent rather than model-selected source/recipient data. One real
Store-backed root regression proves relative `e:#ready` becomes the current Agent's canonical selector,
cross-Project subscription is denied, a real active Turn publishes `#ready`, and the existing Event cursor
reads that exact Turn/data back; disabling the same relative subscription reaches the same durable row.
The existing v51 combined lifecycle regression remains green after the Store running-Turn refactor.
Repository fmt, full workspace all-target compilation, strict root+adapter+Store Clippy and scoped diff-check
are green. The attempted historical subagent long-test filters execute zero tests in the current harness
and are **not** counted as evidence; their changed visible-tool expectations are compile-checked instead.

Schema **v52** adds EventHandler as EventScan's third consumer without turning the Handler registry into a
runtime queue. `EventHandlerRegistry` is the second real leaf on the same private staged-registry core used
by EventType. It owns only inert typed native definitions: stable Extension/local ID, bounded declared
pattern, schema version, exact registration revision and the concrete in-process implementation type.
Registration creates no Store cursor, pins no retention and grants no Event authority. The lock-free
`EventHandlerRegistryReader` revalidates the exact registration before returning a descriptor or typed
implementation; unrelated Handler definitions do not stale a handle, while exact removal/re-registration
does. The common Extension/local-ID validation moved into the existing private registry core rather than
being duplicated between leaves. Canonical EventPattern syntax remains Store-owned and is validated when a
trusted host actually activates the inert definition.

The durable owner is deliberately smaller than an extension runtime. `event_handler_cursors_current` owns
only one StoreScope/placement-bound activation per `(extension,handler)`: schema/registration identity,
normalized pattern hash, activation generation, `active|suspended|lagged`, explicit service principal +
opaque authenticated authority ref/generation, private baseline/scan position and lag reason.
`event_handler_receipts_current` owns **one** deterministic in-flight receipt for that ordered consumer:
activation generation + Event.id + Event Store position. It never copies Event payload/data, Handler output
or product state. Handler/product read models and external-effect idempotency remain outside AW.

Activation is explicit and separate from definition registration. `start=now` baselines at the current safe
Event tail; `earliest_available` starts immediately before the oldest Event still promised by the existing
seven-day-or-newest-65,536 logical retention floor. A compatible suspended reinstall resumes the retained
cursor/receipt and keeps activation generation; an updated compatible executable registration may advance
only its registration revision. A lagged Handler never silently resumes through ordinary activate:
`events_handler_rebaseline` is the explicit recovery operation and mints a fresh activation generation/
baseline. StoreScope or structural placement mismatch likewise transitions active/suspended state to
`lagged`; service-principal authority loss is instead retryable blocking, so authority restoration can
resume without pretending the resource moved.

`events_handler_poll` is the lower bounded host-scheduler seam and creates no worker/backoff loop. With no
receipt, EventScan may privately advance proven nonmatches/denials; Unknown holds progress. On a visible
authorized candidate AW persists one deterministic `ehr_...` receipt and returns the existing public-safe
Event projection. Re-poll before ACK reloads immutable Event truth and returns the **same receipt/Event**.
No cursor advances past that candidate. `events_handler_ack` revalidates the exact current definition,
activation, service binding, structural placement, source visibility and DisclosureManifest closure by
running the same EventScan candidate again; only then does one transaction delete the receipt and advance
the cursor to that Event position. Repeating the immediately committed ACK is idempotent through the
persisted last-acked receipt. A stale placement lags instead of ACKing; an unavailable/revoked service or
deeper authority leaves progress unchanged.

This is intentionally not EventInput delivery: no recipient Agent, no Agent rev, no causal-delivery budget
and no copied pending Event queue. It also does not fabricate the future `ExtensionContext` callback inside
Store. A trusted native/product host obtains the typed implementation from EventHandlerRegistry, polls one
authorized delivery, performs its own idempotent/product work using immutable `Event.id` as provenance, and
ACKs only an accepted result. That preserves at-least-once semantics and keeps uncertain external-effect
receipts where they belong.

The same cut narrows two shared third-consumer mechanics instead of duplicating them: Event selector hashing
now lives in EventScan, the public-safe Event projection is reused from Event read, and
`event_retention::earliest_available_after` derives from the same logical retention-floor calculation used
for expiration. No generic cursor manager or Jobs+Events traversal was added.

Focused v52 evidence remains compact: Handler staged-registry **1/1** proves typed implementation retrieval,
unrelated-definition stability, invalid-stage revision neutrality, exact removal staleness and
re-registration renewal. The real Store Handler lifecycle regression **1/1** publishes retained Events,
activates from earliest available, proves the same deterministic receipt/Event replays until ACK, proves ACK
and immediate ACK replay idempotency, delivers a second Event, suspends without losing its unacked receipt,
resumes the compatible activation at the same generation, and proves an explicitly lagged cursor stays
lagged until rebaseline increments generation. EventScan **1/1**, projection **1/1**, EventType **1/1** and
the existing combined Event lifecycle/migration regression **1/1** remain green; migration now exercises
v44→...→v52. Repository fmt, full workspace all-target check, strict affected all-target Clippy and
scoped diff-check are green. The historical broad Store result remains
**226 green / 4 stale downgrade-fixture reds** and was not rerun.

Schema **v53** closes sealed Phase-2 step 12 without adding a topology service or merged cursor. Event
placement now has a third private shape, `universe`, for the reviewed broad Agent-subtree grammar:
`d:<exact|*>.i:<exact|*>.p:*.a:*...`. Exact Agent and exact-Project/`a:*` placement are unchanged.
The syntax helper only recognizes that shape; Store placement remains authoritative.

The Store completeness proof is authority-scoped. For a broad universe, the existing resource owner resolves
the caller to its current user and enumerates only **active Domains with active membership for that caller**,
optionally filtered by an exact Domain. For every included Domain it proves (a) the Domain's existing
`authority_store_id` is this StoreId and (b) every active Workspace is the existing `hosted` kind on this
Store's local Machine. If any currently-authorized matching Domain/Workspace is remote, unknown or otherwise
not wholly local, admission fails closed; an already-live cursor becomes stale and subscription/Handler
becomes lagged. Hidden Domains never enter this query, so their creation or remote placement cannot perturb
another principal's affinity or reveal topology.

No global/per-user topology generation was introduced. The durable placement token still binds
`StoreScope + normalized selector`; every use recomputes the caller's authorized completeness before scan
and before progress. This is intentional under the **live resource-owner invariant**: current production
owners create/project Domain/Workspace placement but do not retarget `domains.authority_store_id` or
`workspaces.host_machine_id` in place. Workspace writer failover has its own writer epoch/revision but does
not move Event-store placement and therefore must not spuriously stale Event cursors. A future reviewed
owner that adds in-place Event-store movement must expose a monotonic placement fence before such moves are
accepted by this proof; v53 does not invent that dormant state today.

Concrete source visibility remains separate from placement completeness. A broad Event source must still
match the selector's exact/wildcard Domain+Principal coordinates, the scanning principal must still hold
current Domain membership for that concrete source, and the exact source Agent still requires current
`view`; DisclosureManifest authorization remains after source visibility. Revoking membership therefore
privately denies future concrete matches rather than revealing or retroactively replaying them. Gaining
same-store authority can expose future matching Events without needlessly invalidating the cursor; gaining
authority to a remote Domain makes completeness stale instead of silently returning a partial world.

All three durable consumers use the same actor-aware placement proof:
- `events.read` returns `cursor_stale` on incomplete authorized universe;
- Agent subscriptions lag and stop retention pinning/delivery;
- EventHandlers lag and require explicit rebaseline.
The final EventInput transaction also recomputes structural completeness **and** re-runs the same
placement-aware `source_visibility` evidence before admission, closing scan→commit races where Domain
membership or one-store completeness changes after the advisory EventScan.

Persistence changes are mechanical only. v53 rebuilds the three existing durable placement tables to extend
their CHECK from `agent|project` to `agent|project|universe`, preserving cursor/subscription/Handler
identity, private progress and Handler receipts. No placement-index/topology table was added. The existing
v44→... migration regression now reaches v53.

The model contextualizer is widened only to shapes the Store can now prove: exact Agent, exact
Project/`a:*`, and `p:*.a:*`, `i:*.p:*.a:*`, or `d:*.i:*.p:*.a:*` Agent universes. Source and recipient
remain implicit/current; unsupported mixed wildcards still fail before Store dispatch. Actual authorization
and one-store completeness remain Store-owned rather than being inferred from the model string.

Focused v53 evidence uses one grouped three-consumer regression rather than parallel fixtures. Two **real
Agents in two distinct authorized local Domains** publish matching `#ready` Events. The broad cursor reads
both; the Agent subscription self-suppresses its own Event and accepts the other Domain's EventInput; the
Handler receives/ACKs both. A hidden principal's remote Domain leaves all three consumers current. Changing
one Domain actually authorized for the caller to a remote authority-store fixture makes read stale and
subscription/Handler lagged, proving no partial world. EventSubject **2/2**, the cross-Domain grouped
regression **1/1**, Handler lifecycle **1/1**, combined Event migration/lifecycle **1/1**, model selector
contextualization **1/1**, real model router **1/1**, repository fmt, full workspace all-target check,
strict affected Clippy and scoped diff-check are green.

Schema **v54** closes sealed Phase-2 step 13 and the Event phase. The schema-owner migration runs one
SQLite-serialized compatibility transaction over every remaining v36 `agent_job_event_sources` row. For
each source it first proves the legacy `SourceEventBook.next_event_revision` equals the generic
`event_sources_current.next_event_rev`, then atomically writes
`delivery_cutover_rev = current next_event_rev`. That revision is the first DL-200 delivery-owned revision:
all names below it remain legacy-only; the whole revision at/above it is DL-200-only. Because the write,
subscription translation, pending bridge and legacy-pending drain share one transaction, crash either leaves
the old v53 owner intact or publishes the complete cutover. Restart reads the durable cutover; it never
guesses ownership.

Legacy source rules translate to **exact Event subjects**, not another broad event bus. Their tiny
`event_legacy_subscription_compat` sidecar retains source/name, legacy generation, effective scheduling mode,
cutover revision and the original wake creator/authority. A collision with an already-active ordinary DL-200
subscription does not overwrite that subscription: `shadow_existing=1` preserves its creator, generation,
baseline and progress, while one candidate performs the normal admission and then an explicit legacy-shadow
admission under the old wake authority. A non-shadow translated row is just the normal subscription owner
with compatibility identity attached. New non-empty legacy `jobs_subscribe` admission is fenced after
cutover; empty cleanup remains harmless.

Only genuinely pending pre-cutover deliveries bridge. Existing dual-written Event envelopes are reused when
present; otherwise v54 writes one deterministic immutable compatibility Event fact for the exact
source/revision/name. The EventInput owner remains the only admission linearization point. Legacy delivery
identity is deterministic over source + revision + recipient + legacy generation + effective mode, so
same-revision result/settled rules with the same effective queue mode coalesce exactly once independent of
legacy pending JSON order. `event_legacy_input_compat` stores only the scheduling/provenance sidecar; the
typed EventInput remains the factual Agent input and the old pending JSON is cleared after successful bridge.

Already-accepted legacy `qi_...` Inputs are never re-minted. Migration identifies the existing factual
ActorQueue/Input pair and adds only `legacy_event_input_compat` disclosure provenance keyed by that exact
Input ID. The frozen historical ceiling is deliberately conservative: only the factual recipient actor can
be proven from the accepted Input without replaying a second ACL policy engine. If the legacy queue's
`job-event:<sha256(source_ref)>` sender can be matched uniquely to a canonical source, the manifest also
retains the normal `agent_source` authority root. A later reader/fork outside the frozen actor is therefore
allowed only when that reconstructed source root independently reauthorizes current `view/share`; without
source reconstruction the old Input remains hard-frozen. A viewer merely present in the current ACL at
cutover is explicitly **not** inferred as historical disclosure. The sidecar is pulled into descendant
history manifests through the existing run/ancestry owner; no accepted Input identity or history fact is
rewritten.

Post-cutover source lifecycle keeps the old JSON only as frozen compatibility evidence. `commit_source`
no longer calls `SourceEventBook::commit`, custom publication no longer advances its revision, and no new
legacy pending row is produced. The generic source counter alone advances. A source first created on schema
v54 is born with `delivery_cutover_rev=1`, so a resource created after migration cannot reopen legacy
delivery accidentally.

The runtime bridge remains worker-free. The existing factual source-transition `deliver_source_events`
wake point drives only translated compatibility subjects through normal `event_subscription_deliver`.
Accepted compatibility EventInputs are then projected into existing ActorQueue custody under their exact
`edi_...` delivery ID. `run_once` binds that immutable EventInput into the next Turn before the ordinary
queue ACK, so causal/provenance ownership stays with EventInput. Live-owner registration and later source
wakes reconcile any compatibility EventInput that has no factual `runs.event_input_delivery_id`; existing
queue custody is idempotent, making a crash between EventInput commit and queue projection recoverable without
a new worker or queue.

Focused v54 evidence stays grouped: `v54_cutover_bridges_pending_once_and_fences_legacy_delivery_owner`
**1/1** proves exact cutover rev, pending result+settled coalescing, pending-order independence, existing
generic-subscription shadowing, unchanged accepted `qi_...` identity, conservative non-declassification of
a later ACL viewer, frozen legacy book, post-cutover system/custom revision ownership, legacy subscribe
fencing and fresh-source cutover-at-1. The combined attached-Turn/Event migration regression **1/1** now runs
its legacy phase explicitly under epoch 53 and migrates v44→...→v54. Existing Agent Jobs group-authority
regression **1/1** remains green. Repository fmt, full workspace all-target check, strict
`aw-tools + aw-store + aw-cli` Clippy and scoped diff-check are green. Zero-test generic name filters are
not counted as evidence.

**Phase 3 first prerequisite is now implemented locally.** `aw-agent-core::source_driver` owns the
first final SourceDriver registry leaf from day one and reuses the same private staged-registry publication
core as EventType/EventHandler. Durable `DriverKey` is only stable built-in/Extension namespace + local
driver ID; it contains no runtime generation or artifact version. `DriverSchemaPin` stores the artifact
kind (`binding|anchor|recovery`) and that artifact's adjacent schema version separately. Exact native
`SourceDriverHandle<T>` validity pins one registration revision/type/schema snapshot, while durable
`SourceDriverRegistryReader::resolve` looks up only stable DriverKey + artifact schema so unrelated leaf
publications cannot stale persisted source state.

The leaf is intentionally add-only in this first cut. SourceDriver removal/replacement is **not** exposed
until Store owns the complete set of live SourceBindings, live Checkpoint SourceAnchors and unresolved
Prepared/Unknown RecoveryDescriptors. That prevents an API caller from supplying an incomplete dependency
list and bypassing the durable pinning invariant. Later compatible replacement will mutate this exact leaf,
not migrate to another registry.

The shared source/recovery vocabulary also lands here without creating a recovery coordinator:
- `SourceName` enforces v1 `[a-z][a-z0-9_-]{0,63}`;
- `SourceAccess = read_only|read_write` and `CheckpointPolicy = required|ephemeral`;
- `SourceSetLimit` defaults to 128 and host configuration may only lower that effective limit;
- a separate absolute validator enforces the 1024-source corruption/safety ceiling;
- `RecoveryDescriptor` stores stable DriverKey + recovery schema + prepare ID + immutable prepared-source
  identity + at most 32 typed recovery fields (`id|digest|version|reference|opaque_handle`);
- `PreparedSourceOperation` shares that exact descriptor for Capture and Restore;
- `RecoveryInspection<T>` is exactly `NotStarted | Completed { result, evidence } | Unknown`;
- `ExternalEvidence` is either immutable/non-revocable identity evidence or a durable **opaque** provider
  fence handle. A held-fence handle is explicitly documented as not being publication authority by itself;
  the later lower constructor must still hold the live provider fence valid through the complete AW commit.
There is no generic credential/value blob, bearer-token field, driver-key database or second driver catalog.

All serde-backed durable values expose explicit `validate()` paths so Store-open/recovery can fail closed on
decoded state rather than trusting constructors. SourceDriver schema support is declared separately for
binding/anchor/recovery as `compatible_from..=current`; durable resolution rejects missing/incompatible
artifact schemas. The focused SourceDriver regression **1/1** proves staged publication, exact typed
implementation retrieval, stable durable schema resolution across an unrelated leaf publication,
unsupported recovery-schema rejection, the 128 effective / 1024 absolute SourceSet bounds, and the
opaque-fence/Completed recovery vocabulary. Repository fmt, full workspace all-target check, strict `aw-agent-core` Clippy and scoped diff-check are green.

Schema **v55** extends the existing logical Sandbox owner with
`sandbox_source_bindings_current`, keyed by exact Sandbox + validated SourceName. Each row retains
stable DriverKey + binding_schema, non-secret source identity/materialization locator, access,
checkpoint policy and binding revision. Existing Sandboxes migrate with an empty SourceSet, not an
inferred repository. The shared core `SourceBinding` validates names, driver/schema and bounded
opaque identities; checkpoint policy defaults to required. Project-authorized Sandbox snapshots expose
only bounded binding metadata, not protected source identities/locators.

The trusted Rust-only `sandbox_create_fresh_with_sources` uses the existing Sandbox constructor and
one transaction for the complete pre-existing materialized SourceSet. It checks the Store's effective
host bound, duplicate names, full binding shape and exact installed schemas before publication. It
does not call a driver, grant source authority or serve as an effectful capture/restore constructor.
The default bound is 128 and the host may only lower it through Store configuration; existing rows
remain readable if policy is lowered. Decoding rejects an overfilled set above the absolute 1024
ceiling. No general source-set replacement/removal or host RPC is promoted yet.

Exclusive Store open, trusted-local direct startup (currently empty installed registry), and staged
SQLite backup restore revalidate live bindings through the exact SourceDriver registry before
serving. Per-binding `compatible|recovery_required` is a durable diagnostic, not authority.
Missing/incompatible pins retain the exact binding, identity, schema and revisions; reinstalling
compatible definitions revalidates without rewriting binding truth. Only changed diagnostics are
written. No fallback driver, replay, cleanup or registry removal is introduced. Until source
realization and lifecycle support land, both explicit and legacy layout-only Agent selection refuse
source-bearing Sandboxes (no implicit empty replacement); source-bearing close also refuses.
Unexpected persisted Agent/source-bearing Sandbox associations fail closed on open. Existing Agent
Sandbox bindings remain immutable.

The grouped real Sandbox-owner regression **2/2** covers v40 layout/close compatibility and v54→v55
disk migration, atomic named-set admission, protected metadata, missing/incompatible restart,
compatible reinstall with different runtime registration revisions, direct-open degradation, staged
backup restore revalidation, lowered host limit, absolute corruption ceiling and no source-bearing
Agent admission/close. The existing SourceDriver leaf regression **1/1** remains green.
Full workspace all-target check, strict `aw-agent-core + aw-store` all-target Clippy, repository fmt
and scoped diff-check are green.

The first concrete built-in Git SourceDriver is available through `aw-git/source-driver`. The default
Git review library remains Agent-independent; trusted hosts explicitly register the concrete
`GitSourceDriver` in the existing add-only leaf with an absolute trusted Git executable. Stable key
`builtin/git` retains binding schema 1, anchor schemas 1–2 and recovery schemas 1–3
(capture 1–2, restore 3). No new registry or ambient driver installation. The driver's SourceRef identifies the local common/object directories; its materialization
pins the exact worktree/admin directory plus canonical path. The shared platform DirectoryIdentity
exposes its existing local filesystem identity, not a cross-machine resource ID or authority.
Unexpected directory replacement, alternate object databases, executable filters and partial clone
are refused. No network, ambient Git config, hooks or replacement objects enter capture.

Read-only capture planning emits the shared `PreparedSourceOperation` with a bounded canonical
recovery descriptor, candidate checkpoint/source identity, original binding and exact base commit.
Schema 2 additionally binds a Git-normalized flat tree fingerprint and real index/untracked observation.
The host must durably retain the descriptor and hold its live source barrier before execute.

The same bounded tree observation serves planning, capture and revalidation. It uses committed HEAD
plus tracked index paths, applies final working-tree contents/deletions and includes nonignored
untracked regular files. Tracked symlinks remain tree entries; untracked symlinks/reparse paths are
not traversed. Executable conversion filters, partial clones, hidden/conflicted index entries and
untracked nested repositories fail closed. Git performs normalized blob hashing in bounded batches.
Initialized submodules must themselves be clean and contribute only their exact HEAD gitlink;
uninitialized empty submodules preserve the indexed gitlink. Missing paths are deletions. No nested
object retention or fetch is implied. Unsupported native symlink representations fail closed.

Execute revalidates the Prepared observation before effects. A final tree equal to HEAD retains the
base commit. Dirty capture builds two independent private indexes seeded from HEAD, writes their exact
observed trees, and requires matching tree/status fingerprints. A deterministic synthetic commit binds
the exact prepared identity, captured tree and original base parent. The original HEAD, branch and
real index remain untouched. Both cases create one private
`refs/aw/checkpoints/<checkpoint>/<source>` ref by absent-old CAS, never overwriting an existing ref.
The typed GitSourceAnchor carries exact base/captured commit identity and source/access/checkpoint
metadata. Read-only retention validation checks snapshot-local object closure, including the dirty
base, without walking unrelated history.

Inspection reopens only the exact prepared binding and validates the operation's private ref,
commit closure, and (for schema 2) captured tree and synthetic preparation identity. Absent,
changed or damaged retention is Unknown, never automatic replay or cleanup. An interrupted capture
may leave unreachable objects or operation-private index residue for future reconciliation.
Completed returns immutable Git content evidence; the ref is not a live fence or authority. The
future Store constructor still owns durable retention and must hold AW source/cleanup barriers
through publication, including final source/HEAD revalidation. Schema-1 clean-only recovery remains
compatible and preserves its original admission and anchor semantics. No public checkpoint,
retirement or effectful Store constructor is introduced here.

Isolated Git restore now uses the same Prepared descriptor construction and existing SourceDriver.
Read-only planning binds the exact retained anchor, origin checkout, host-selected absent destination
and private canonical parent identity. A fresh linked worktree is registered at the original base HEAD,
with an operation-specific Git lock reason. Its real index is seeded from the base; dirty content is
materialized from the captured tree through a private index, without checkout of the synthetic commit.
Clean restore has no private-index overhead. Source HEAD, branch, index and contents are unchanged.
No ambient credentials, hooks, network, submodule initialization or fetch are invoked by the driver.

Restore reuses the bounded tree observation, checking the actual base index independently from the
captured tracked-path context. Captured symlinks and ignored-but-tracked additions are restored even
when untracked relative to the base. Unknown extra files are refused. Unchanged gitlinks remain empty
uninitialized directories; deleted gitlinks are absent. New/changed gitlinks and directory replacements
of base gitlinks require separate materialization and fail closed before the effect. Destination private
custody must be platform-supported. The driver does not grant access to shared Git metadata.

Read-only recovery checks exact registered detached base, operation lock reason, retained anchor,
destination identity, base index and final contents. Missing, partial or changed candidates remain
Unknown, never blindly retried or deleted. Completed mutable materialization returns a HeldFence
identity for the required live AW local source/destination barrier; neither that handle nor Git's
worktree lock supplies authority. The Store publication owner must acquire/retain the real barrier
through commit. Candidate retirement, cleanup, grant realization and the durable Store constructor
remain pending; no automatic destructive cleanup is introduced.

The grouped real Git regressions and full `aw-git --features source-driver` suite **32/32** prove
clean/dirty capture and retention/restart, schema-1 compatibility, effect-free planning, exact
tracked/untracked contents and gitlinks, clean/dirty restore at original base after source HEAD
moves, preserved indexes, explicit private candidate identity, partial checkout and changed
content/index/lock/parent refusal. Strict Git feature Clippy, default-feature-independent Git
all-target check, full workspace all-target check, repository fmt and scoped diff-check are green
on L5. No Windows-native runtime qualification is claimed.

Schema **v56** adds `checkpoints` and `checkpoint_sources`, starting empty on migration.
The core SourceAnchor carries DriverKey + anchor_schema, immutable version/retention identities,
name and captured access/checkpoint policy, and bounded typed non-secret identity fields. The
same identity-field validator serves recovery descriptors (existing RecoveryField aliases/wire
unchanged). SourceSet validates coverage, unique names and the shared effective/absolute source
bounds. Git converts its typed clean/dirty anchors to/from this common envelope without losing
base/captured OIDs or private retention identity. Store has no Git dependency.

Checkpoint rows retain exact sealed HistoryBase/head and immutable source Agent identity,
coverage, creator/note/time and indexed authenticated request provenance. A live checkpoint's
generated FK retains the existing HistoryBase; retirement can preserve original identity and
replay without that live root. Source rows retain only immutable driver anchor data and captured
layout metadata. SQL protects immutable anchors and live source retention; compatibility diagnostics
can change. The lower transactional publication helper admits the complete set and resolves exact
anchor schemas; it is private, with source-bearing use limited to storage qualification until the
effect-fenced constructor lands. No production caller can inject arbitrary source anchors.

Trusted Rust-only history-only construction uses the existing latest-settled-history seal and
current Agent view authority; the trusted host must admit checkpoint-create capability and pass its
stable scoped envelope request identity. Indexed replay lookup precedes target resolution; exact
replay preserves the original checkpoint even after newer history or retirement, changed request
semantics refuse, and lost view prevents payload disclosure. No Agent rev/ACL/history-pointer
mutation and no external effects. Metadata get rechecks current view and exposes source name,
driver/schema, captured maxima and schema diagnostic only; protected source/anchor/retention
identities remain withheld. No public checkpoint RPC or source-bearing create/restore is promoted.

Existing owner/direct startup and staged backup restore now share one read-side registry snapshot
and one compatibility transaction for bindings and retained checkpoint anchors. Missing or
incompatible artifact schemas retain exact durable truth and mark recovery_required; compatible
reinstallation clears diagnostics without rewriting identity or advancing Agent/Sandbox revs.
Retired anchor rows awaiting cleanup remain dependencies until removed. This is schema
compatibility, not evidence of actual retained objects. The registry remains add-only; v57 adds unresolved recovery descriptor custody/pinning to
the existing construction operation receipt, not a speculative replay catalog.

The grouped real disk checkpoint-owner regression **1/1** covers v55→v56 migration, settled
history during an active turn, replay/current ACL, revision neutrality, immutable source storage,
bounded complete-set admission, metadata redaction, incompatible restart, compatible reinstall,
staged restore/direct open and hard corruption ceiling. Existing Sandbox owner **2/2** and
SourceDriver leaf **1/1** remain green. Git feature suite **32/32** includes real typed anchor
roundtrip. Strict affected-crate all-target Clippy with the Git source-driver feature, full workspace
all-target check, repository fmt and scoped diff-check are green.

Schema **v57** extends the existing immutable construction audit receipt family, not a new
operation/replay table. One exact replay index spans the historical task-only action and the
current typed construction receipt. Existing task-bearing Agent creation uses the shared
claim/lookup/CAS transition functions; historical receipts decode without rewriting audit
facts and recover their original stable creator from the matching security audit fact.
The source-preparation index uniquely reserves the operation-owned prepare identity.
Current receipts carry semantic operation, authenticated scope/creator, origin Agent, original
request/fingerprint, typed candidate IDs, optional initial-task custody and an optional complete
PreparedSourceSet. Ordinary task-only creation preserves its established scope and fingerprint
semantics; full contextual replay/preflight ordering remains part of the shared constructor cut.

The core PreparedSourceSet validates the existing effective/absolute source bounds, unique names
and effect identities, common operation and owner-minted preparation identity; descriptors retain
exact DriverKey/recovery schema and bounded non-secret fields. Capture claims identify their
candidate checkpoint; restore claims identify the fresh Agent/Sandbox candidate. Complete schema
admission and claim happen transactionally before any future external effect. Exact request or
prepare-ID reuse cannot create another claim. History-only checkpoint creation and task-free Agent
creation cannot consume a previously Prepared effectful request under changed semantics.
Full descriptor data stays in the owner-private audit receipt; security audit metadata receives
only operation/state, avoiding disclosure and duplicate large descriptor payloads.

Owner/direct startup and staged backup restore now also stream the indexed initial source
claims, resolve their exact current receipts, and validate unresolved per-source recovery pins
against the same registry snapshot as bindings/anchors. The current receipt must preserve original
candidate and descriptor identity. Compatibility is a derived diagnostic, not a rewrite of the
immutable receipt or authority to execute. Missing/incompatible definitions preserve Prepared/
Unknown custody; compatible reinstall resolves the same durable schema regardless of runtime
registration order. A lower host limit cannot erase old dependencies. No driver is invoked on open.
Source-bearing claims cannot become Applied or Rejected through the task-only transition path;
that requires future proven publication/cleanup. No source-bearing production constructor or
candidate resource is exposed by this slice.

The grouped construction-owner disk regression **1/1** covers v56→v57 migration and legacy
receipt decoding, exact named capture/restore custody, duplicate/mismatched/unsupported/over-limit
claims, shared checkpoint replay namespace, no public candidates, CAS Unknown, schema degradation/
reinstall and staged backup restore. The actual task-bearing Agent create/replay regression **1/1**
passes through the new receipt owner. Checkpoint owner **1/1**, Sandbox owner **2/2**, SourceDriver
leaf **1/1**, strict affected-crate all-target Clippy, workspace all-target check, repository fmt and
scoped diff-check are green. The broader Agent-host test group is **1/2**: its unchanged
legacy nonempty Job Event subscription fixture is denied by the v54 cutover; this slice does not
change that Event owner or claim the broader group green.

The Store-local source mutation barrier reuses the existing local coordination execution-lease
owner. The validated SourceMutationSet derives one stable scope per DriverKey + SourceRef,
deduplicating names/worktrees/artifact schemas of the same source without weakening the original
named-set bound. The same scope derivation accepts binding or anchor sets. The exclusive persistent
Store owner acquires the complete set in one transaction, under its operation-owned preparation ID.
Source claims last for the owner incarnation (no timed renewal); acquisition refuses both active
claims and hazards. Unrelated source sets may proceed. No new lease table, registry or migration.
The ordinary timed coordination admission and source-set acquisition share the same lower lease
mechanism and source acquisition reaps/checks the owner once for the whole set.

The non-cloneable host-only barrier checks exact StoreScope/process/lease generation and preparation
identity. Transactional settlement can release all scopes in the final AW publication commit;
rollback retains all claims. Explicit Unknown preserves hazards; dropping an unsettled token
never releases it, and an owner restart converts abandoned active claims into hazards. The raw
generic write/execution lease and hazard-resolution APIs cannot acquire, renew, settle or release
reserved source scopes. The existing fresh Sandbox source metadata publication checks the same
scopes inside its transaction. No driver effects, source grants or model/RPC admission are added.

This is a Store-local coordination primitive, not proof that arbitrary filesystem writers or
another Store are fenced. Source-bearing Agent execution stays closed until its Process/effect
admission and structural Sandbox mutation share this barrier; cross-Store/external authority
needs the reviewed driver/provider fence. An unresolved barrier is intentionally not recoverable
by a generic lease release; the recovery owner must inspect the exact operation first.

Grouped source-barrier disk regression **1/1**, affected coordination regressions **3/3**,
Sandbox owner **2/2**, construction receipt **1/1**, strict Store all-target Clippy, full workspace
all-target check, repository fmt and scoped diff-check are green. Unchanged Git/Phase-2 suites
were not repeated.

Trusted checkpoint capture preparation now reads the exact current named Sandbox bindings, selects
all required or an explicit nonempty named set, resolves its binding schemas, checks current Agent
view and open same-Project Agent/Sandbox placement, and fences the settled HistoryBase plus legacy
active-run/hazard boundaries. The lower source-bearing seam refuses empty auto sets before planning;
the eventual public auto wrapper must use history-only construction for that case. The independently
authorized host supplies a read-only planner outside SQLite, receiving the bounded canonical binding
revisions and owner-minted checkpoint ID. Before any effect, one transaction repeats the exact
observation, resolves recovery schemas, acquires the complete mutation scopes and commits the
existing Prepared receipt. No candidate checkpoint is published. Replay checks precede target
resolution/planning; partial, mismatched and stale source plans refuse.

The receipt now retains exact selected binding revisions, Sandbox rev, history base, current
Agent access generation, selection and note. This additive optional capture boundary is decoded
alongside prior v57 receipts and checked for immutable equality and binding/recovery schema
dependencies during startup inspection. The live non-cloneable PreparedCheckpointCapture exposes
the exact trusted driver plans and revalidates receipt, leases, history, placement and ACL together.
Its Unknown transition and whole-set hazard settlement commit atomically even after view
revocation. No generic release or source-bearing terminal publication path is opened. Actual
source capability and external fence admission remain the trusted host/driver responsibility;
source-bearing Agent realization and writer integration are still closed.

The grouped capture-preparation disk regression **1/1** exercises a real active/settled Turn,
required and named selection, stale binding/history, missing/partial selection, replay and
revocation, durable exact receipt + active barrier and atomic Unknown hazards. Source-bearing
binding rows in this regression are a test-only fixture, not a production realization path.
Checkpoint owner **1/1**, source barrier **1/1**, construction receipt **1/1**, Sandbox owner
**2/2**, task-bearing Agent constructor **1/1**, strict Store all-target Clippy, full workspace
all-target check, repository fmt and scoped diff-check are green.

The same capture token now supports read-only inspection for fresh and recovered operations.
Trusted recovery locates the original unresolved receipt by authenticated caller/request identity,
checks current Agent view and exact compatible binding/recovery schemas, and atomically reclaims
only that receipt's complete source hazard set. Existing execution lease generations advance
under the exclusive owner; live, missing, released, foreign or prior-restore-generation claims
cannot be substituted. Recovery does not re-admit the old set under a lowered new-operation
limit. There is no new operation claim, replanning, automatic execution or generic hazard release.

The trusted inspector receives the complete original binding/descriptor set and compatible registry
reader outside SQLite under the live barrier. Only a complete ordered set of matching completed
anchors and validated evidence returns InspectedCheckpointCapture. Current receipt, disclosure
and barrier are rechecked after inspection. Partial, NotStarted, Unknown, mismatched or failed
inspection preserves whole-set Unknown custody. The non-cloneable inspected token exposes
anchors and evidence identities, not execution or publication authority. A stale current source/
history boundary may be inspected with independent source authority, but fails Store-side
revalidation; a saved external fence handle is never a live provider fence.

The grouped capture-owner regressions **2/2** exercise exact original descriptor inspection
after a real disk owner restart, missing drivers, live barrier exclusion, lost/partial fixture
effects, recovery without a second Prepared claim, stale placement, wrong anchor and NotStarted
refusal, and current view revocation. Test-only source-bearing Agent association is removed
before restart and reinstated only for boundary qualification; the production realization gate
is unchanged. No public checkpoint publication or automatic cleanup is introduced.
Source barrier **1/1**, construction receipt **1/1**, checkpoint owner **1/1**, affected
coordination **1/1**, strict Store all-target Clippy, full workspace all-target check,
repository fmt and scoped diff-check are green.

Inspected captures now publish through one shared source-bearing construction boundary.
Core SourcePublicationProof distinguishes revalidated immutable/non-revocable evidence from
an actual provider-owned SourcePublicationFence guard; the latter must guarantee the exact
evidence and authority until dropped. Immutable content alone is not non-revocable authority,
and a saved HeldFence handle cannot enter the immutable branch. The trusted verifier receives
the exact original named descriptors, bindings, anchors and inspected evidence outside SQLite.
It must revalidate actual driver results, source/capture authority and fingerprints. The proof
set is complete and identity-matched; guards are owned through commit or rollback (static
generic dispatch, no new registry). This seam relies on reviewed host/driver implementations,
not a claim that all concrete provider fences are implemented.

The private shared construction receipt publication function checks the original unresolved
receipt and exact preparation-owned barrier, invokes the existing resource owner inside one
immediate transaction, verifies the candidate result, records Applied and settles the whole
barrier atomically. The checkpoint owner revalidates current view/access generation, exact
Sandbox/source revisions, settled HistoryBase, quiescence and schemas in that transaction.
Checkpoint row, all anchors, local checkpoint.created commit-log provenance, Applied receipt
and released source claims have one commit boundary. Failed verification or rollback preserves
Unknown custody and source hazards; no partial public resource. The guards are dropped only
after the transaction and Store connection guard finish. No Agent revision fanout; optional
public Agent changed Events remain separate.

History-only and source-bearing replay share the indexed checkpoint result lookup and original
semantic fingerprint; the trusted source-bearing replay method returns the same disclosed
published snapshot without planning/inspection. Unresolved claims remain non-retryable and
changed semantics refuse. Source-bearing Agent realization and public host RPC remain closed.

Grouped capture-owner regressions **2/2** now also cover final-transaction view revocation
during external verification, saved-fence-handle refusal, actual fixture-provider read guard
held through commit/rollback, rollback after partial anchor insertion, exact Applied replay
and released complete-set leases. Checkpoint owner **1/1**, construction receipt **1/1**,
source barrier **1/1**, task-bearing Agent create **1/1**, SourceDriver **1/1**, strict
Core/Store all-target Clippy, workspace all-target check, fmt and scoped diff-check are green.

Restore now has a trusted lower preparation/inspection path for source-bearing checkpoints.
It resolves the original live checkpoint's exact retained HistoryBase (never the source
Agent's newer head), uses the existing Derive/Share/HistoryGrant audience checks and
destination Project writer authority, and requires independent host source/materialization
authorization. Private and current inherited access use the ordinary history-fork rules;
cross-Domain inherited ACLs fail closed. Custom initial ACLs, task custody and history-only
baseline restoration remain pending. The existing exact-history constructor accepts the
retention owner's resolved source; there is no restore-specific Agent constructor.

The bounded immutable checkpoint SourceSet is referenced by ID and set digest, not copied into
a second source owner. The same receipt retains the original request fingerprint, checkpoint
history and coverage, destination Project/writer epoch, title/access, host binding digest,
fresh Agent/root/branch/Sandbox IDs and complete per-source restore descriptors. The unresolved
receipt is a retention dependency; retirement/cleanup must preserve the retained anchor rows
until recovery completes. Additive receipt fields decode old v57 facts; startup resolves both
anchor and recovery schemas. No migration.

Read-only planning precedes one transaction rechecking current authority, exact checkpoint,
destination writer/layout and absence of private candidates. Capture and restore reuse
claim_sources_in, require_current_sources_in and mark_sources_unknown in the existing receipt/
coordination owner. No external effect precedes Prepared + whole-set barrier commit. Restart
inspection reclaims only the original hazards and inspects the original descriptors, never
replans. Complete ordered binding results must preserve captured names, driver/source
identities, access maxima and checkpoint policies; current compatible binding schema and
evidence are checked. Partial, mismatched, failed or unknown inspection keeps whole-set
Unknown custody. A retired checkpoint cannot pass final restore revalidation.

The grouped restore disk regression **1/1** covers retained history after source advance,
shared exact-history constructor in a rolled-back transaction, view-only denial, no empty
source fallback, private fresh IDs, replay, changed layout, missing drivers, partial fixture
effects, exact restart recovery and retirement refusal. No actual source-bearing Agent or
Sandbox is published by this slice; the existing source-bearing realization gate remains
closed. Concrete provider effect and fence integration is still separate.
History owner **4/4**, capture owner **2/2**, checkpoint owner **1/1**, construction receipt
**1/1**, source barrier **1/1**, task-bearing Agent create **1/1**, strict Store all-target
Clippy, full workspace all-target check, fmt and scoped diff-check are green.

Restore now consumes the shared source publication boundary. The trusted verifier receives
the exact inspected binding results and original anchors/descriptors, validates destination
isolation and source authority, and returns the complete live publication proof set. Final
Store transaction repeats retained history, current destination/writer and source compatibility
checks. Known existing same-Project layouts refuse fresh restore. Physical isolation, including
path aliases/external writers, still belongs to the reviewed host/driver verifier.

The existing Sandbox owner publishes the private candidate with all restored bindings, and
its constructor-owned FreshSandbox token enters the ordinary resource/Agent/exact-history
constructor. Initial selection never creates an intermediate auto Sandbox, never rebinds an
existing Agent, and checks the fresh same-Project layout. Agent, Sandbox, HistoryGrant,
commit-log provenance, Applied receipt and complete source lease settlement share one commit.
Failed publication rolls back every resource; the original receipt and hazards remain
recoverable. The replay lookup uses the original request fingerprint and current destination
Agent disclosure, even if the checkpoint is subsequently retired.

Source-bearing restored Agents are discoverable/readable with ordinary admission held. This
is not a second publication state or a source grant. The shared source-execution gate denies
legacy Session activation/model context, future Actor admission, queue Claim and attempts to
open admission; auto Sandbox selection does not fall back to a source-less alias of the same
layout. Startup accepts only held quiescent source-bearing associations with exact layout/
Project placement; incompatible driver schemas degrade binding metadata without erasing
the published Agent. No source-bearing runtime effects are enabled, and no prior runtime
authority, credentials, leases, staged inputs or Vault state are copied. The host/driver
realization and SandboxGrant admission cut is still required before these Agents may execute.

Grouped restore **1/1** now also exercises actual atomic publication of the fresh held Agent
and Sandbox, exact retained history, failed HistoryGrant insertion rollback, lease settlement,
current replay after checkpoint retirement, restart with missing/reinstalled driver and
direct/model/queue/open-admission refusal. Capture **2/2**, Checkpoint **1/1**, Sandbox **2/2**,
History **4/4**, receipt/barrier/task-bearing create **1/1 each**, Actor admission **2/2**,
Session view **6/6**, strict Store Clippy, workspace all-target check, fmt and scoped diff-check
are green.

V58 adds agent_sandbox_grants_current, one durable evidence row per exact Agent/Sandbox
binding. No grants are synthesized from existing Agents, source bindings, Project authority
or restored history. The trusted host supplies independently authorized exact Agent,
Sandbox, actor PrincipalId/stable user, policy ref/digest and authority ref/generation,
plus named source ceilings pinned to DriverKey, SourceRef and binding revision. Issuance
checks current Project writer authority, open placement, exact actor Submit/access
generation and all compatible current binding pins. Revoke retains a monotonically
increasing grant revision; stale CAS or source replacement cannot follow a name to
another binding. Unchanged issuance is idempotent. Grant changes do not fan out Agent
or Sandbox revisions and do not claim to revoke an existing Process.

The lower trusted preflight checks current Agent/Project placement, actor/access
generation, grant revision/state and independently supplied live host policy identity.
Exact current binding schemas/identities must match the recorded and host-authorized
pins. Effective source mode intersects binding maximum, persisted grant ceiling,
current host source ceiling and current tool ceiling. Missing names grant no access.
Core SourceAccess::intersect/permits and NamedSourceAccess are reusable; actual
physical mount/network/device policy remains in its existing owner. SourceGrant
preflight is a read-only observation, not a capability or durable authorization to
execute. Direct exact actor ceiling only in this cut (group-backed host policy may
authorize an exact actor; no group-wide grant expansion). Source-bearing Agents
remain held, including after successful grant issuance/preflight. Actual host policy
resolver, typed SandboxDriver realization and live effect/writer participation are
required before enabling source-bearing runtime execution.

Grouped grant regression **1/1** covers populated v57→v58 disk migration, absence
of implicit grants, independent authority on a shared Sandbox, current actor/ACL
generation, source/host/tool maxima, mismatched host subject and stale policy/source
pin refusal, revision-neutral grant issue, revoke/reissue and missing/reinstalled
driver restart. Test-only source insertion into held shared Sandboxes does not
enable production structural mutation. Existing Sandbox owner **2/2**, checkpoint
owner including capture/restore **4/4**, receipt/barrier/SourceDriver **1/1 each**,
strict Core/Store all-target Clippy, workspace all-target check, fmt and scoped
diff-check are green.

The final typed SandboxDriverRegistry leaf now uses the existing StagedRegistry
publication primitive and the shared NativeDefinition implementation custody also
used by SourceDriver. Add-only until live/unresolved execution dependencies can be
checked; typed handles bind the owning registry and exact registration. No physical
Sandbox policy or Process owner is introduced.

Trusted host source-effect handoff now resolves a live policy/tool guard outside
SQLite, observes the exact current grant and requested named modes, pins the
destination writer/layout/Store scope, and prepares an inert driver capability
outside the transaction. The one-shot start repeats that observation under the
existing complete-set mutation-barrier transaction before handing the capability
to the original effect owner. Read and write source exposures both participate.
The host guard is retained through the start future and dropped before the
existing effect owner waits/settles. The caller must own durable operation intent
and its exact effect ID; the handoff adds no independent execution/replay ledger.
No source-bearing Agent runtime route uses this seam yet, and held admission stays
closed. Reviewed concrete host resolver, driver containment and runtime effect
ownership remain required; the frozen physical Sandbox plan is unchanged.

The source-effect lease settles independently of current grant revocation.
NotStarted releases without mutation revision; factual Settled of a write-capable
effect advances Sandbox rev once with local source-change provenance and lease
release in the same transaction. Unknown retains the whole hazard set. Abandoned
claims stay fenced; exact effect-owner recovery and public Sandbox changed Event
projection remain pending. No synthetic Agent rev fanout.

Grouped effect regression **1/1** covers actual fixture file handles and writes,
typed registration/cross-registry refusal, stale grant at start, guard lifetime,
complete read/write exclusion, post-revocation settlement, no-start neutrality
and Unknown across restart. No production containment or Process launch is claimed.
All Sandbox owner tests **4/4**, checkpoint/capture/restore **4/4**, receipt/barrier/
SourceDriver **1/1 each**, strict Core/Store all-target Clippy, workspace all-target
check, fmt and scoped diff-check are green.

The SQLite-only aw-host source-effects feature now consumes the exact prepared source
effect through the original PipeProcess / aw-process owner. ProcessToolAuthority
composes the independent live source-policy guard with the original authenticated
ToolBindingAuthority evidence (exact Process effect, actor and Sandbox scope).
Both read-side preflight and the final source-claim commit use the existing synchronous
ToolBinding publication fence; no synchronous lock crosses await. Revocation after
that admission uses the original cancellation/authority-loss signal through the spawn
control and the original Process owner's wait. No new ToolPolicy grant is minted.

PreparedPipeLaunch carries the trusted driver's already-built command and typed
launch pins, not a layout-only PipeSpec fallback. All PipeSpec/driver commands share
the same existing output preparation and aw-process spawn path. start_with_authority
transfers the source-policy guard together with the capability into the existing
spawn control's lane-owned cancellation probe; caller drop during queued/actual spawn
cannot release those pins before the lane finishes. Ordinary start keeps its guard
in the owning start future for non-detached effects. No new queue, Process lifecycle,
physical Sandbox implementation or per-launch registry is introduced.

PipeLaunchFailure preserves definite NotStarted vs Unknown from the actual shared
runtime, without fabricating ProcessTerminal. The original effect owner receives the
actual PipeProcess plus source custody, or the launch failure plus source custody,
and must record its original effect fact before settling. SourceProcessLease uses
the actual known ProcessTerminal and reviewed driver proof of source quiescence;
a stop operation reaching a live scope or an empty Unix process-group observation
alone cannot prove descendants cannot still mutate sources. Unproven quiescence
preserves Unknown. Output completeness remains independent of physical settlement.
NotStarted releases without Sandbox rev; settled write-capable effects advance it
once through the existing Store settlement transaction. Terminal facts remain with
the original owner, including if settlement fails.

Grouped host regression **1/1** executes a real fixed trusted fixture Process with
current ToolBindingAuthority, driver pins and a real disk Store; revoked preparation,
pre-cancel and OS refusal, actual source mutation, original receipt, post-revocation
settlement and unproven quiescence across restart. It is not a proof of arbitrary
shell containment. No model/RPC launch path has been promoted. Existing physical
Bubblewrap BwrapPlan owns its own child; do not route it here by creating a second
Process owner or bypassing frozen physical work. Held source-bearing Agent admission
still refuses legacy Turn/tool/queue routes. Host **14/14**, existing PipeProcess
**27/27**, Sandbox owner **4/4**, strict Host/Adapter/Store all-target Clippy,
workspace all-target check, minimal build and fmt/diff-check are green. Minimal
normal dependency tree excludes aw-store/rusqlite; minimal check retains the
two existing CLI dead-code warnings (configured_agent_options/local_provider_account).

Direct journaled tool source effects now use SandboxEffectOrigin::Tool {turn_id,call_id}
and the original live ToolBindingSnapshot. Admission resolves the exact active original
ToolStarted on the authoritative Agent/Turn, verifies unique intent/no terminal,
initiating actor (original AuthoritySegment or ordinary run identity), source/effect/site,
current grant and admitted writer epoch. The source claim ID derives from that immutable
run_events sequence. ProcessToolAuthority supplies its exact original tool binding and
cannot use an unlinked Host origin. Generic trusted non-tool host operations retain
their existing seam; the journal-linked ID namespace is excluded from raw barriers.

The existing immutable commit_log owner records one local source custody fact atomically
with complete-set lease acquisition, keyed by the original ToolStarted. It retains
canonical named effective modes and one exact versioned-binding set digest, Sandbox/
Store-generation/driver identity and the original journal pointer. No argument/output
or materialization copy, new table, execution ledger, or runtime authority is introduced.
An already claimed original intent cannot launch again even after source scopes release.
The existing original ToolFinished is the logical receipt authority. Known source release
requires that unique matching terminal, independently proved physical quiescence/no-start,
and the live exact barrier; release provenance references the terminal sequence and commits
with lease release and the existing Sandbox rev advance. A missing/mismatched terminal
leaves Unknown, rather than creating a synthetic receipt.

Trusted terminal-linked recovery checks current View/Project writer, original immutable
claim/terminal and Store generation, exact complete binding set and compatible SourceDriver
schemas. It reclaims only the original hazards, inspects outside SQLite, and settles via
the same source owner. No current tool/SandboxGrant reissue is required for factual
settlement; the trusted inspector separately authorizes inspection and proves quiescence.
Unknown preserves hazards. Released custody returns the prior disposition without
reinspecting, rerunning or advancing Sandbox rev. Incomplete original tool receipts still
need their original journal/reconciliation owner; this does not fabricate a ProcessTerminal,
infer physical quiescence from ToolFinished, or yet support multiple Job nodes per tool.

The existing grouped host regression now uses real TurnJournal begin/Assistant/ToolStarted/
ToolFinished/finish and real fixture Processes. It covers missing intent, duplicate prepared
launch, reserved identity, no-start terminal, missing terminal refusal, actual receipt,
unproven physical settlement, missing driver restart and exact recovered release/replay.
Only the test associates an admitted source-free Turn with a held source-bearing Sandbox.
Host **14/14**, Sandbox owner **4/4**, checkpoint/capture/restore **4/4**, source barrier
and construction receipt **1/1 each**, strict Host/Store all-target Clippy, workspace
all-target check, fmt and scoped diff-check are green.

The direct native filesystem integration now uses PreparedNativeRequest, the original
canonical parser/limits/executor/result projection shared with the ordinary rooted tool
adapter. No second filesystem engine or compatibility fallback on source-aware calls.
NativeFilesystemDriver pins the independently authorized exact source directory via the
existing platform CapabilitySet/PreparedGrant owner, compares the physical root identity,
and restricts the capability to the effective read/write mode and original tool root.
Initial admission is one directory and exactly one source in the Sandbox; multiple or
overlapping source layouts need a reviewed complete physical policy. Source materialization
verification and independent physical authority remain with the trusted host resolver, not
caller-supplied model paths. No arbitrary shell/remote containment promotion.

SourceFilesystemRoute installs explicitly through the original OperationRouterSlot and
Agent ToolResult hook; exact Agent/Session/branch, direct host tool, original actor/source/
effect/site, ToolBindingAuthority and Actor Envelope checks are reused. It refuses Graph/
Process/control/legacy native arguments rather than falling back to the ambient executor.
Installation refuses another tool authority or an occupied router slot. A weak registry
authority reference breaks the route→registry→slot ownership cycle; invocation upgrades
only while the effect is live. Native and Process share SourceToolAuthority. Tool origin
now carries the full original ToolCall so the actual arguments are compared against the
immutable ToolStarted; they are not copied into durable source custody. The source barrier
and current authority commit precede the original blocking worker; its pinned directory
and live source-policy guard stay with the worker even when the awaiter is dropped.

Actual tool return precedes ToolFinished. defer_until_tool_finished persists one compact
positive source quiescence/no-start disposition in the existing local custody facts, keeping
the complete barrier hazardous until the matching original receipt commits. ToolResult
settles that exact claim using the original actor and no new effect authority. Restart
manager recovery consumes recorded proof without another inspection or launch. Reclaim,
release fact, optional Sandbox rev and complete lease release share one transaction for
recorded proof; failure rolls all back. Unknown still requires original inspection.
No pending in-memory completion map, additional table, duplicate tool receipt, or second
execution lifecycle. The callback does not infer quiescence from a logical result.

Grouped native host regression exercises real pinned read/write, symlink escape denial,
changed original arguments refusal, no fallback, original TurnJournal receipt and post-
receipt hook, and missed hook followed by disk restart/release without reinspection.
Dropping the Agent/route releases Store ownership. Held source-bearing Agent admission
is still closed; the route is an explicit reusable host composition, not yet installed
by the production Actor Service. The concrete Git resolver is covered by the next slice below.
Host **15/15**, native adapter **99/99**, router **3/3**, tool binding authority **6/6**,
Sandbox **4/4**, checkpoint/capture/restore **4/4**, source barrier/receipt **1/1 each**.
Strict Core/Host/Adapter/Store all-target Clippy, workspace all-target check, minimal
build and normal dependency SQLite exclusion, fmt and scoped diff-check are green
(minimal retains its two existing CLI dead-code warnings).

GitSourceDriver::verify_materialization now checks an independently approved absolute
checkout path and local directory identity before Git inspection. It reuses the original
binding_repository/source+checkout stamps and returns the Repository's retained identity
pins. A replaced directory or repointed Git administration mapping cannot inherit the
original binding. Dirty mutable content is not mistaken for a restore fingerprint.
The actual SourceDriver registered in SessionStore is looked up by typed handle; no
duplicate registry, durable registry revision or new source grant.

GitNativeSourceResolver composes the current independent host guard and physical approval
with exact Store SandboxGrant preflight, selects one authorized compatible Git binding,
and verifies its materialization. The original checkout pin stays live until the native
CapabilitySet pins that exact directory in the requested effective mode; no launch-time
pathname reopening. Native source realization excludes the checkout's .git pointer/
directory and actual Git admin/common directories within the root, using existing
capability exclusions. This is not a new Git process sandbox or a claim about arbitrary
external writers/aliases. Independent physical policy and private-artifact registry still
come from the trusted host, never from the persisted SandboxGrant alone. Source
verification runs on a blocking worker, before the existing effect claim; final admission
rechecks the exact selected binding/authority/layout as before.

SourceFilesystemRoute::configure now uses configure_routed_native through the existing
adapter registration/policy/parallelism owner and original router/hook. The selected
canonical native tools have no ambient backend, even if the router is removed. No root
open or private-artifact reconciliation during registration; no Jobs, shell, wake/control,
legacy native shapes or remove without separate durable private-artifact admission.
Explicit tool selection only, same builder authority and limits; no replacement of an
occupied router slot. This is the reusable host builder seam for source-aware activation.
The optional aw-host/git-source-effects feature is enabled by the product workspace
feature; generic source-effects-only hosts do not need Git.

Existing grouped native regression runs with the actual Git driver when enabled (and
with the original generic fixture otherwise), real source read/write, .git exclusion,
no ambient root during registration, original journal/receipt and restart settlement.
The existing Git restore regression checks native realization of the exact restored
binding and wrong root/physical identity/repointed .git refusal. No new production
Actor Service admission is enabled: HostAgentActivation still requires the independent
live host policy resolver and source-aware admission across activation/queue/journal/
context. Do not loosen those gates merely because a configured native route exists.
Git repository **32/32**, Host **15/15** with Git and **15/15** without Git,
native adapter **99/99**, router **3/3**, Sandbox and checkpoint owners **4/4 each**.
Strict Git/Host/Adapter/Store all-target Clippy, workspace all-target check, minimal
build with no Git/SQLite normal dependencies, fmt/scoped diff-check green. Minimal
retains the two existing CLI dead-code warnings.

NativeSourceApproval owns one explicit independently approved source directory and
exact Agent/actor/Store binding, retains its physical identity pin, and derives the
policy digest from the actual native approval. It is not a registry or a reconstructed
persisted grant. The trusted host supplies the source binding, directory access, original
private-artifact owner and stable authority identity/generation; it must not reuse a
withdrawn generation. Publication uses the original Project-writer-authorized
SandboxGrant CAS. Live withdrawal prevents new reads, waits for admitted guards and
releases the pin permanently; it does not fabricate a Process stop or automatically
mutate durable grant evidence. Current Store grant and tool/Actor authority remain
independent requirements. Trusted host lookup now has an exact authoritative
AgentExecutionBinding and live Store-owner identity check.

GitNativeSourceHost composes that approval, the actual registered Git SourceDriver,
and the existing typed native realization handle. Verify materialization against the
independently approved physical directory, revalidate live authority at resolution,
refuse non-native or beyond-ceiling selection, configure one root-free Agent builder
with a fresh per-build router slot, and preserve exact original receipt settlement.
No automatic grant or ambient path fallback. A persisted grant without live approval
does not authorize execution.

HostAgentActivation has an explicit workspace-feature Git native host selection;
the original Store activation gate runs before legacy tool/root realization or the
native builder. Native selection would install only the approved tools, no Job runtime,
wake/control capabilities or inherited ambient router. The production source-bearing
gate remains closed across activation, queue, model context and journal. This slice
provides the host composition seam but does not claim a live source-bearing Actor,
production config/RPC issuance, or physical Process containment. Other agent journal
work was preserved.

The existing native grouped regression exercises the concrete approval owner in both
Git and generic builds, separate grant publication, wrong Store/backing Agent refusal,
Git native builder selection, withdrawal with a held guard, denial despite an active
persisted grant, original file effects and restart settlement. The original source-free
task-bearing activation regression still passes. Recovered the interrupted working
tree at f9b9761 and reran its focused gates. Host **15/15** with Git and **15/15**
without Git, Sandbox/checkpoint **4/4 each**, router **3/3**, original task-bearing
Actor activation **1/1**. Strict Host/Store/Adapter all-target Clippy, workspace
all-target check, durable-only and minimal builds, minimal dependency exclusion
of Git/SQLite, fmt and scoped diff-check are green. Minimal retains its two existing
CLI dead-code warnings.

Quiescent metadata-only sandbox_sources_set now uses the original Sandbox owner and
Project-writer authority, exact Sandbox rev CAS, current driver compatibility and host
source-set limit. Trusted callers independently authorize old/new sources and the
complete resulting physical layout (including exclusion of removed/omitted sources),
verify already-materialized bindings and retain live authority through publication.
No materialization, deletion, remount or external driver effect is executed. Effectful
changes still need original Prepared custody. The existing complete old source set and
incoming source scopes must both be free of active/Unknown claims inside the same
immediate transaction; no extra persisted lease or receipt for a SQLite-only mutation.
The shared legacy layout quiescence check is reused by checkpoint capture and mutation:
exact tool-root run/hazard key plus the whole backing Session of every sharing Agent.

First attachment is limited to an unused Sandbox with no other known open exact tool
root. Existing source-bearing mutation requires held Agent admission. Final-source
removal remains refused until verified source-free layout/physical retirement support;
no ambient legacy fallback. Exact no-op changes preserve revisions and events; each
real change advances Sandbox rev once and uses that generation for the changed binding
(initial publication uses rev 1). Removal/reinsertion cannot resurrect an old grant,
even for identical SourceRef/materialization. Unchanged binding pins and Agent revs
stay untouched. Local sandbox.sources.changed provenance records only source name/rev,
not opaque locators. Public Event projection and effectful structural realization remain
pending. Existing grouped grant regression uses the production mutation owner: unused
attachment, legacy retrofit refusal, Project authority, complete old/incoming barrier,
limit, non-final detach, identical reattach, stale grant/CAS, idempotency and restart.
Sandbox owner **4/4**, checkpoint/capture/restore **4/4**, barrier and construction
receipt **1/1 each**, real Host source-effect **2/2**, strict Store all-target Clippy,
workspace all-target check, fmt and scoped diff-check green.

Checkpoint owner now provides bounded live metadata enumeration (exact Agent View,
immutable creation-order cursor, since-retired cursor accepted), current Agent Manage
logical delete, and trusted retired-source reconciliation. Retirement is idempotent,
removes the live history GC root, retains the original request/result tombstone and
does not advance Agent rev or disclose source locators. Unresolved restore receipts
retain the checkpoint's history/anchors; refuse retirement until original custody
is reconciled rather than orphaning their history dependency. No independent Project
retention-admin authorization path is introduced yet. Applied restore replay remains
valid after source retirement; fresh restore refuses it.

Retired checkpoint rows and their exact immutable anchor set are the cleanup intent.
Cleanup requires exclusive Store owner, current Manage and independent trusted source/
provider cleanup authority, compatible registered schemas, no live anchor sharing
the driver/source/retention identity, and the whole original source mutation set.
One reserved checkpoint-retention claim identity derives from the checkpoint ID;
reclaim exact original hazards, never active/absent claims as recovery. Retained
cleanup is not new source admission and can exceed a lowered host limit. The trusted
reconciler inspects exact original anchors outside SQLite and either proves absence
or conditionally releases them under its live external authority/fence. It does not
recapture/restore or reclaim materializations/shared backing. Unknown retains all
anchor rows and fences; final receipt-free local transaction revalidates custody and
dependencies, removes all retained rows and settles claims with local provenance.
Already-cleaned tombstones never reinspect. No extra durable cleanup table or ledger.

GitSourceDriver::release_retired_anchor verifies exact source repository identity,
inspects the private checkpoint ref, refuses symbolic/changed/unreadable refs, and
uses no-deref expected-OID conditional deletion; verifies absence, never touches
HEAD/index/other refs/objects. True absence is successful retirement observation,
not evidence of NotStarted for capture. Git without show-ref --exists fails closed.
Provider/cross-Store fencing and independently authorized repository resolution
remain the caller's responsibility. This is a trusted driver primitive, not a
production automated cleanup worker or public RPC. No real user checkpoint or
repository was retired during qualification; only isolated fixtures.

Existing checkpoint/restore regressions exercise actual logical retirement, current
Manage vs View, bounded list, replay, unresolved restore pin, live shared retention,
complete-set exclusion, partial cleanup/Unknown, missing-driver restart and exact
recovery with lowered limit. Existing Git regression exercises exact conditional
release, changed/symbolic refs, absent replay, preserved HEAD/index/other anchor and
substituted checkout refusal. Git repository **32/32**, checkpoint/capture/restore
**4/4**, Sandbox **4/4**, barrier/construction receipt **1/1 each**; strict Git/Store
all-target Clippy, workspace all-target check, fmt and scoped diff-check green.

Source-bearing Sandbox logical close now uses the existing Project-writer lifecycle
owner. Requires exclusive Store ownership, every bound Agent closed, no known live
Agent sharing either exact execution path, legacy layout quiescence and the complete
retained SourceBinding mutation set free of active/Unknown claims. Logical close
does not require a compatible installed driver or a new effect admission limit; it
increments Sandbox rev once and keeps every original binding, generation, materialization
and dependency. Closed retained binding compatibility is revalidated on restart.
A closing/open bound Agent cannot coexist with a closed source-bearing Sandbox.
No physical deletion, mount change, or grant resurrection.

Known closed retained tool-root/working-directory paths are fenced across the Store
(including different Project or cwd) at fresh layout validation, publication, automatic
and explicit selection, legacy execution admission, and real source binding mutation.
An older empty Sandbox cannot re-adopt that retained layout. Matching is exact known
path metadata, not a claim of physical alias/ancestor or cross-Store containment;
independent host physical authority still owns those boundaries. Source rows continue
to reserve the layout until a separately proved physical retirement releases them.
Existing source-bearing execution gates stay held. The original grouped restore
regression now covers actual Agent close, live same-root/different-cwd Agent refusal,
active/Unknown source claim refusal and recovery, missing-driver logical close,
unchanged bindings and physical markers, CAS/replay, legacy/explicit/fresh selection
and mutation refusal, and compatible-driver restart. A test-only connection guard
was dropped before reacquiring the Store for recovery settlement. Sandbox **4/4**,
checkpoint/capture/restore **4/4**, barrier and construction receipt **1/1 each**,
real Host source effects **2/2**; strict Store all-target Clippy, workspace all-target
check, fmt and scoped diff-check green.

Closed-Sandbox reconciliation now uses sandbox_reconcile_closed_sources with the
original exact versioned bindings (including ephemeral sources) and immutable closed
layout. Reuse the original Project-writer/Agent/run/hazard owners, compatible installed
drivers and complete-set coordination claims; refuse open materialization sharing,
open source-bearing exact-path sharing and open derived-child dependencies. Closed
retained bindings are the cleanup intent, not a new ledger. Checkpoint and Sandbox
cleanup share reconcile_retained_sources_in: claim or recover the original reserved
hazard, never steal a live owner, never apply a lowered new-admission bound to cleanup.

The trusted reconciler independently authorizes physical inspection/release and proves
the entire original layout safe for reuse (not merely absence of a locator); any returned
provider/physical guard is held through final Store commit. No default destructive driver
action, shared backing reclamation, or inference of physical authority from metadata.
Unknown or failed final publication retains the original complete set and claims.
Successful release atomically deletes retained bindings, advances Sandbox rev once,
records local release provenance and settles the barrier. A replay performs no inspection.
Retained-path reservation ends only at that commit. The original historical source-bearing
Session remains effect-inert via its indexed immutable Sandbox release fact, even after
a freshly authorized Agent uses a clean recreated root. No Agent revision fanout.
The grouped restore regression exercises open shared dependency refusal, complete-set
exclusion, partial physical release, missing-driver restart, recovery under a lowered
limit, idempotent settlement, and fresh clean layout vs historical Session admission.
Only isolated fixture files are removed; concrete managed Git worktree cleanup and
independent production physical/provider authorization remain to be integrated.
Sandbox **4/4**, checkpoint/capture/restore **4/4**, barrier/construction receipt
**1/1 each**, real Host source effects **2/2**; strict Store all-target Clippy,
workspace all-target check, fmt and scoped diff-check green.

GitSourceDriver::release_restored_materialization now reconciles exact original
managed restore ownership using the original Prepared descriptor and published
SourceBinding. Reuse the existing private parent stamp, source/checkout identities,
detached base, worktree registration/lock marker and exact restored tree/index verifier.
An unchanged clean or captured-dirty checkout may be released after independent
physical authorization. Later edits, ignored extras, changed index/HEAD/marker,
substituted directories, mismatched binding or unavailable original objects fail
closed. Only Git's exact worktree removal is invoked; its two force flags are required
for a locked checkout and captured dirty delta and are gated by these verification
and live host-fence requirements. No unlock/retry gap, broad prune, recursive
caller-side deletion or shared object-store deletion. Revalidate target, registration
and original admin absence; bounded original marker check also refuses a relocated
or partially registered original operation. Absence is a cleanup observation, never
restore NotStarted. No private retention ref is required after retirement; original
commit/tree content must remain available for exact present-worktree verification.

Store owner-private sandbox_restore_preparation retrieves the exact original Applied
restore SourceSet descriptors through the existing indexed immutable construction
receipt. Validate initial/current claim identity, exact candidate Sandbox and bound
Agent/result identity and compatible recovery schemas. No copying locator metadata
into another ledger. Current Project writer and independent source metadata authority
are required; closed retained Sandbox only. It works after checkpoint anchor release
and restart, including a lowered host admission limit. Shared current_source_claim_in
also serves unresolved receipt validation. Trusted host can compose this lookup and
Git driver release inside the existing closed-Sandbox reconciliation, independently
authorizing all source/destination physical fences and proving the entire layout
safe before settlement. No automatic production cleanup worker, arbitrary dirty
worktree discard, unpublished candidate cleanup or provider fence is introduced.
Real Git grouped restore regression covers unchanged clean/captured-dirty release
after checkpoint ref retirement, modified content/extra files/lock/binding refusal,
substituted or moved registration refusal, absence replay and preservation of
unrelated worktrees, original HEAD/index. Store grouped restore regression covers
exact original provenance after retirement/anchor release/restart, missing-driver,
wrong Sandbox/actor and released metadata refusal. Only isolated fixtures were
physically removed. Git repository **32/32**, checkpoint/capture/restore **4/4**,
Sandbox **4/4**, construction receipt/barrier **1/1 each**; strict Git/Store
all-target Clippy, workspace all-target check, fmt and scoped diff-check green.

History-only and empty Auto capture now share the existing immutable checkpoint
publication owner. checkpoint_create_empty_auto verifies the current effective open
Sandbox has no required bindings, anchors latest committed history even during an
unresolved Turn, preserves AutoAllRequired coverage and uses the same Auto request
fingerprint/replay as source-bearing capture. No source effects, no fallback if any
required binding exists. Explicit None keeps its original replay namespace semantics.

checkpoint_restore_baseline restores the exact retained immutable history with the
ordinary fresh Agent/Sandbox constructor and current Project/history Derive/Share/
audience checks. The host explicitly selects and independently authorizes a fresh
destination layout and any already-materialized current baseline sources, holding
physical/provider authority through publication. None may select current destination
baseline sources; empty Auto may include only current ephemeral sources. No captured
source set is ever silently replaced by baseline state. Complete incoming source
scopes must be unleased, source-bearing baseline remains held, source-free baseline
uses ordinary admission. Isolated restore checks exact known open cwd/tool-root
paths across the Store as well as closed retained paths; physical alias/ancestor and
cross-Store isolation stay host-owned. External materialization or other effectful
baseline creation still requires original Prepared custody; no host policy provisioning,
external driver calls, task or custom ACL is added.

Both restore paths reuse publish_restored_agent_in, the original exact-history lower
constructor and candidate result validation. The metadata-only case records one
Applied construction receipt atomically with its resources and no fictitious Prepared
or empty recovery descriptors. Original literal request fingerprint and replay lookup
are shared with captured-source restore; replay returns the current authorized
destination Agent and original coverage, even after checkpoint retirement, missing
drivers or invalid new layout selection. No new receipt ledger or migration.
Existing grouped checkpoint/restore regressions exercise empty Auto at the latest
committed prefix, actual capture/replay identity, captured-source fallback refusal,
View-only and existing layout refusal, current ephemeral baseline under held admission,
required baseline refusal for Auto, incoming barrier, exact history and retired/restart
replay. Required source capture never silently becomes empty Auto. Checkpoint/capture/
restore **4/4**, Sandbox **4/4**, receipt/barrier **1/1 each**, real Host source
effects **2/2**; strict Store all-target Clippy, workspace all-target check, fmt and
scoped diff-check green.

Prepared checkpoint capture and restore can now explicitly abandon their original
private candidates; checkpoint_abandon_capture/restore recover the exact original
hazards for the original authenticated request after restart, never steal a live
claim or replan. Reuse the initial indexed Prepared receipt/current immutable claim
validation, candidate absence checks and complete-set source barrier. Current
inspection disclosure and independent host cleanup authority are required before
effects; callback success proves all original operation-owned retention/materializations
released or absent, without affecting live backing dependencies. Returned external
guard survives final commit. Revalidate exact original receipt, candidate absence
(including checkpoint request publication) and barrier; one transaction appends
Rejected and releases the claims. Failed/partial cleanup remains Unknown with the
whole original recovery identity. Rejected replay does not reinspect or authorize
new construction; Applied resources cannot be abandoned. Existing receipt owner,
no new cleanup state/ledger. Recovery remains available under a lowered admission
limit. Shared candidate absence primitive also serves ordinary restore preparation.

GitSourceDriver::release_prepared_capture reuses exact descriptor/anchor verification,
checked retention absence and expected-OID conditional ref deletion, shared with
retired anchor cleanup. Never infer current HEAD or delete changed/symbolic refs.
Interrupted scratch directories without proven physical custody remain fenced, not
deleted by pathname. release_prepared_restore reuses original private parent,
origin/worktree/operation marker and exact restored tree/index verification and
the existing verified worktree removal/absence check. Exact completed candidates,
untouched registered --no-checkout candidates (no index or foreign content), and
verified absence can be reconciled. Modified or partially materialized content,
uncertain scratch/registration and missing required verification fail closed.
No broad prune, shared backing deletion, or automatic production cleanup worker.
The trusted host must independently verify and authorize original physical
ownership and preserve external fences. Only isolated Git/Store fixtures were
removed in validation. Grouped regressions cover live claim exclusion, partial
cleanup, missing-driver/restart/lowered-limit recovery, terminal replay, Applied
refusal, exact dirty retention release, changed ref and uncertain scratch refusal,
completed and untouched registered candidate release, foreign content refusal.
Git repository **32/32**, checkpoint/capture/restore **4/4**, Sandbox **4/4**,
construction receipt/barrier **1/1 each**; strict Git/Store all-target Clippy,
workspace all-target check, fmt and scoped diff-check green.

Custom initial ACL construction now uses the original AgentCreateAccessGrant,
bounded validation/resolution and Agent ACL initialization primitives. The shared
AgentHistoryForkAccess adds Custom(Vec<AgentCreateAccessGrant>) (Clone, no longer
Copy; existing private/inherit serialized forms unchanged). Ordinary history-derived
agent.create and both checkpoint restore paths resolve the destination-domain custom
principals and publish one complete initial ACL + HistoryGrant, rather than expanding
a private grant one viewer at a time. Explicit custom audience expansion retains
the current manifest/source-share checks (no historical legacy-coverage shortcut).
Destination owner remains implicit; reject duplicate/empty/foreign-domain/owner
entries. Custom requires authenticated destination owner. Before source preparation
and again at publication, restore revalidates the complete audience and current
history/source disclosure. No new ACL owner, source grant, provider authority, or
Agent revision fanout. Original request fingerprint/receipt preserves literal access
semantics; initial task custody remains separate.

Grouped restore regression exercises custom ACL on baseline and actual source-bearing
restore, invalid audience refusal before planning, exact viewer history and permissions,
one HistoryGrant, initial revs and no SandboxGrant. Existing history fork regression
also exercises ordinary agent.create(from=...) custom access. The initial test-only
SandboxGrant assertion used a wrong column and was corrected. Broad agent_host state-shell
test still fails at its unchanged legacy replace_agent_job_subscription call, which
is deliberately denied after Phase-2 cutover; not fixed by weakening that gate or
changing unrelated Event tests. Task-bearing Agent create regression passes.
Final focused gates: checkpoint/capture/restore **4/4**, history owner **4/4**,
task-bearing Agent create **1/1**, Sandbox **4/4**, construction receipt **1/1**;
strict Store all-target Clippy, workspace all-target check, fmt and scoped
diff-check green.

InitialTask now owns shared candidate-local queue identity minting, encrypted
payload custody identity and initial Pending publication for ordinary Agent create
and captured-source checkpoint restore. New task receipts pin the trusted
execution_site; historical task-only receipts decode with None and preserve their
original encoding. Original queue request ID derivation is unchanged. Restore
request adds optional task (omitted None preserves old serialization/fingerprint);
task-bearing fingerprint includes the task digest, never plaintext. The lower
checkpoint_prepare_restore takes an explicit trusted execution_site argument.
Task validation and inert custody minting precede driver planning; original
Prepared receipt and complete source barrier commit before encrypted payload write.
Failed write/verification retains Unknown, with the complete original descriptors
and task custody. No new candidate or re-encryption on replay/recovery.

Publish re-verifies exact encrypted task custody under the original source barrier
before the final transaction. Shared Agent/history/ACL/Sandbox constructor appends
one ordinary Pending queue fact (original candidate, site, current writer epoch)
in the same transaction as Applied and barrier settlement. Source-bearing admission
stays held; the queue cannot dispatch. Task text never enters receipt/audit metadata.
Unpublished source abandonment deletes the exact private task only after all
source cleanup succeeds, before atomic Rejected/settlement; partial cleanup
preserves the task and claims. Terminal replay does not repeat effects or delete
an Applied input. Normal queue owner handles deletion after publication.
No new queue, task lifecycle or receipt ledger. Source-free/empty-Auto baseline
with an initial task remains explicitly unsupported pending task-only Prepared
custody/recovery without a fictitious source barrier.

Grouped restore regression verifies separate encrypted input, exact site across
restart, failed final Applied publication rolls back Agent/Sandbox/history/ACL/
queue while retaining custody, exact single Pending input, changed-task replay
refusal, held queue claim refusal, partial abandonment preserves input and
successful abandonment deletes it, normal queue deletion before close. Existing
task-bearing Agent creation remains green. Final focused checkpoint/capture/restore
**4/4**, task create **1/1**, construction receipt **1/1**, Sandbox **4/4**, encrypted
queue restart integration **1/1**; strict Store all-target Clippy, workspace
all-target check, fmt and scoped diff-check green. The first queue unit filter
matched zero tests and is not counted.

Task-only baseline restore now admits optional initial input for None and empty Auto
using the original InitialTask, queue custody and construction receipt. The baseline
API takes an explicit trusted execution_site (same as captured-source preparation).
No-task restore still performs one metadata-only Applied transaction, with unchanged
receipt encoding and replay fingerprint. Task-bearing baseline pins the original
canonical source-set selection digest and destination binding/history boundary,
without copying opaque materialization locators into a second owner. Existing
compatible-driver/source-set/fresh-layout and unleased preflight checks run before
the local task write and again at publication. Baseline sources are independently
authorized, already materialized, and not operation-owned effects.

The existing exclusive Store owner and connection guard serialize the bounded local
encrypted write, final transaction and explicit recovery/abandonment. No new lock,
source lease, empty barrier, or long-lived external callback in that critical section.
Open the existing vault (initialization before claiming task custody); Prepared
commits before ciphertext write. Shared PreparedQueueCustody methods reuse the
original AEAD/identity/digest checks on an already-open SecretStore, avoiding
connection reentry. Missing master with original prepared baseline custody refuses
vault regeneration. Unresolved task-only restores retain their exact checkpoint
history root and block retirement even without SourceDriver dependencies.

checkpoint_resume_baseline inspects original task ciphertext, exact indexed
Prepared/current receipt and candidate, current authority and independently
authorized original layout/source selection. It never rewrites missing ciphertext
or performs external materialization. Publish the fresh Sandbox/Agent/history/ACL/
Pending queue/Applied atomically. Failed publication retains Unknown; ambiguous
commit never overwrites an Applied fact. Applied replay before current context
returns the existing result. checkpoint_abandon_baseline removes only the private
original task, never baseline files or an Applied input, and atomically rejects
the original receipt. Source-free baseline admits ordinary execution; any sources
keep admission held. Existing grouped restore regression covers rollback after
queue insertion, task-only retention, abandonment and unchanged baseline files,
source-free pending input, held empty Auto with restart resume and exact selection
refusal, terminal replay and no fictitious source claims. Final focused gates:
checkpoint/capture/restore **4/4**, construction receipt **1/1**, task create **1/1**,
Sandbox **4/4**, SecretStore **6/6**, queue restart/missing master **2/2**; strict
Store all-target Clippy, workspace all-target check, fmt and scoped diff-check green.

Concrete captured-source Git checkpoint restore now composes the registered
`GitSourceDriver` with the existing Store owners in
`aw-host::source_checkpoint::GitCheckpointRestoreHost` (git-source-effects).
Fresh restore replays Applied before selecting layout or asking for authority;
otherwise the trusted host supplies an inert layout and one live, independent
whole-set `GitRestoreFence` covering current disclosure, repository
administration/retention, destination isolation and physical/provider authority.
The driver checks approved canonical checkout and parent identities, exact
anchor/descriptor locations, and refuses ambient ancestor discovery. All named
locations must match the captured SourceSet, without overlapping destinations
or origins. Plan read-only, then use the original durable Prepared receipt
and source barrier before worktree effects. The actual host fence remains
held through driver revalidation, fresh Agent/Sandbox/history/optional initial
task/Applied publication and cleanup settlement. A saved fence handle, directory
pin or Git worktree lock is not authority. Explicit resume freshly authorizes
and inspects the original descriptors only; no blind retry, replan or new
candidate. Explicit abandon invokes exact Git candidate release under current
cleanup authority through Rejected, with Applied protected. No new schema,
registry, execution ledger or Agent-to-Sandbox rebinding.

One grouped disk regression captures two dirty Git sources via the ordinary
Store owners, rejects incomplete approval before effects, aborts final
publication, reopens the Store, refuses a different destination, resumes the
original materializations with a live guard held through publication, replays
Applied and abandons a second unpublished candidate. Both original HEADs
and indexes remain unchanged. Host **16/16**, Git **32/32**, Store checkpoint
owner **4/4**; strict Host/Git all-target/all-feature Clippy, workspace all-target/all-feature
check, scoped rustfmt and diff-check green. This is a trusted blocking host composition seam, not production
authority provisioning or RPC admission; the embedding authority owner must
supply the real physical/provider fence and ensure cross-Store/alias exclusion.
Only captured Git SourceSets are supported here; effectful baseline, mixed
driver coordination and arbitrary partial/scratch cleanup remain separate.
Source-bearing Agent/Turn admission stays held.

Managed closed-Sandbox Git retirement now composes the original Store
`sandbox_reconcile_closed_sources` and Applied restore-provenance lookup with
`GitCheckpointRestoreHost::reconcile_closed_sandbox`. The independent whole-layout
`GitRestoreFence` covers exact original source/parent identities and physical
cleanup authority through the existing settlement transaction. Shared driver
checks bind the approved origin/target and retained binding to the original
descriptor even after checkpoint-anchor release. Only the complete unchanged
initial Git binding set is supported; changed generations, mismatched locations
and overlapping destinations refuse. Support one managed checkout root or a
private directory whose direct children are exactly the managed checkout
locations, with cwd contained in the root. Foreign entries refuse before any
removal. Exact driver release proves each worktree/registration absent, then
the entire root must be absent or empty under the live fence. No parent removal,
unrelated-file deletion, broad prune, shared backing GC or new cleanup ledger.
Partial cleanup keeps the original full binding set and layout reservation;
reconcile only that custody, including after restart and a lower admission
limit. Already released Sandboxes replay without another authorization or probe.
The extended grouped Host regression uses two real dirty Git restores, actual
checkpoint retention release, normal Agent/queue/Sandbox close, wrong location
and foreign file refusal, real partial cleanup with later user work preserved,
and exact recovery/replay. Host **16/16**, Git **32/32**, strict affected
all-target/all-feature Clippy, workspace all-target/all-feature check and scoped
fmt/diff passed. Production physical/provider fences remain supplied
by the embedding authority owner; arbitrary layouts, changed bindings, mixed
drivers and general partial/scratch cleanup are not promoted.

Effectful versioned baseline restoration now uses the original Prepared restore
constructor, source barrier, encrypted initial-task custody and atomic publication.
`CheckpointRestoreLayout` distinguishes independently selected retained destination
versions from the historical checkpoint SourceSet. The original receipt stores the
exact baseline anchors once as operation inputs, not checkpoint history or a second
source owner. Explicit None accepts required or ephemeral versions; empty Auto
accepts only ephemeral versions. Neither can substitute captured sources. Bounds,
canonical names and registered schemas are checked before driver preparation;
startup compatibility and recovery use the original materialization inputs.
`GitCheckpointRestoreHost::restore_versioned_baseline` shares the existing replay-first,
fenced execution/inspection/publication path; resume and abandon need no new route.
The public result preserves original history coverage, the checkpoint remains empty,
and source-bearing admission stays held. A new claim must fit the existing receipt
encoding bound with room for its terminal outcome. No migration or new ledger.
The grouped Host regression uses independently selected already-retained dirty Git
versions; checks captured-source/empty-Auto refusal, failed publication with task,
history retention, missing-driver restart, exact resume and replay, and task-free
ephemeral Auto abandonment. Host **16/16**, checkpoint owner **4/4**, construction
receipt **1/1**, strict affected all-target/all-feature Clippy, workspace
all-target/all-feature check and scoped fmt/diff passed.
Production baseline selection and retention authority
remain the embedding host's responsibility; creating a new version/snapshot or
unversioned baseline assets is not implemented by this slice.

Concrete fenced Git checkpoint capture and retention reconciliation now compose
`GitCheckpointCaptureHost` with the same registered driver and original Store
Prepared/replay/inspection/publication/abandonment owners. `GitSourceLocation`
records exact named independently approved checkout identity. Shared checkout pin
verification refuses noncanonical paths, changed directory identity and ambient
ancestor discovery before Git probes; approved capture planning reuses the same
read-only driver planner. The whole selected set and original descriptor/binding/
checkpoint identities are checked before first effects and on recovery. New capture
replays before approval and runs only after Prepared; resume inspects only, while
abandon conditionally releases exact unpublished retention. Immutable Git commit
content does not imply immutable authority or retention: the actual independent
`GitSourceFence` remains held through the Store commit. Logical retirement remains
`checkpoint_delete`; `reconcile_retired` checks the exact full retained anchor set
against approved Git repositories and holds that same authority through existing
Store settlement, including failure. Already absent refs may reconcile; no broad
prune, backing GC or worktree removal. No new Store owner, schema or ledger.
The existing grouped two-source Host lifecycle regression now uses this host
instead of hand-composing capture callbacks: incomplete approval, failed capture
publication, restart, wrong location, exact resume/replay, separate abandoned
capture, retention deletion followed by failed Store settlement, and exact retry
of reconciliation with absent refs. Restore, baseline and closed-Sandbox recovery
remain in that same fixture; original HEAD/index unchanged. Host **16/16**,
Git repository **32/32**, strict affected all-target/all-feature Clippy, workspace
all-target/all-feature check and scoped fmt/diff passed. Production authority
provisioning and arbitrary scratch cleanup remain explicitly open.

v59 owns named Agent VaultGrant references only in `agent_vault_grants_current`.
Final `VaultProviderRegistry` uses the existing staged publication and typed native
implementation custody; registration advertises projection kinds, not authority.
Agent Manage + current independent provider attach guard + exact Agent rev govern
attach/replace. One Agent rev advance mints a unique grant generation; no-op is
idempotent, null removes even after close. Actor stable identity, existing access
generation, exact entry/projection/scope, provider authority generation and original
Store restore scope are checked; no secret bytes or key locator in Agent metadata.
Metadata lists are bounded and redacted, require independent binding-metadata authority,
and do not assert provider availability from saved evidence. No implicit Vault grant
copy on shared Sandbox, history/ACL inheritance or checkpoint restore.
Concrete `SigningVaultProvider` uses the existing SecretStore implementation under a
provider-owned private root, registered Broker projection and explicitly provisioned
dedicated signing keys. `with_vault_broker` is a trusted local synchronous consumer
boundary, not model dispatch: the real provider read guard and original Store writer
transaction span exact grant/actor/entry/scope/admission validation and the bounded
domain-separated HMAC operation. No raw secret read API, arbitrary target or Process
projection. Rotation/revocation govern future use without Agent fanout; provider
restart requires new independent authorization (fresh authority identity). Provider
configuration/key lifecycle and root maintenance remain host-owned, not backed up or
restored with Agent grants; failed key deletion does not undo factual withdrawal.
Grouped real SecretStore regression covers populated v58->59 migration, signing,
registered definition/subject checks, independent attach authority, ACL broadening,
Store reopen, provider rotation/restart, non-inheritance, held admission and closed
cleanup. Four existing source-owner migration fixtures now simulate v59 downgrade
correctly and check the current schema constant. Final focused Vault **1/1**,
checkpoint **4/4**, construction receipt **1/1**, Sandbox **4/4**, Host **16/16**,
strict affected all-target/all-feature Clippy, workspace all-target/all-feature
check and scoped fmt/diff passed. The one broad default-feature Store lib run
was **235/244** before the
four v58 assertion corrections; all four now pass in the focused rerun. Five
unchanged legacy fixture failures remain: Agent shell invokes the disabled legacy
Job Event subscription; v38 principal downgrade drops referenced tables; v35
remote-start downgrade leaves agent_state_current; v34 remote-view downgrade
leaves policy_admission_current; remote-view reconnect asserts obsolete v35.
The new migration adds no domain-principal dependency and changes none of those
owners. Full suite not claimed green or rerun on the corrected tree; parent build
was not rerun. Do not repair unrelated owners as part of this checkpoint.

Process-level derived Vault proof projection now composes the original
`PreparedSandboxEffect`/ToolStarted claim, exact source lease set, current Sandbox
and ToolBinding authority, registered SigningVaultProvider and current named Env
VaultGrant. `SandboxEffectLaunch` is an owned one-shot revalidation boundary, not
new admission or settlement ownership. The lane rechecks the original intent,
source bindings, writer and complete held leases; the common Vault check verifies
exact grant/actor/access/Store/provider generations. Its synchronous read-only
IMMEDIATE transaction and live provider/tool guards cover OS spawn and scope
attachment. `SpawnControl::new_fenced` and `SpawnOnce` are Agent-neutral,
opt-in; the original Process retains all factual launch results. Cancellation and
absolute deadline are checked again before OS spawn. Driver pins stay held through
launch/attachment; a refused unused token is definite no-spawn. No second Process,
ledger, durable proof or schema change. Ordinary launch uses the same spawn/attach
helper without allocating a launch fence. `start_source_process_with_vault` selects
one explicitly authorized provider-defined integration, `AW_VAULT_SIGNING_PROOF`:
a domain-separated HMAC over length-framed Store ID/generation, exact Agent/actor,
binding/entry/scope, original effect ID, grant revision and bounded challenge.
The key remains encrypted in the provider backend; only the derived proof reaches
the approved child environment. Explicit or ambient reserved-name collisions refuse;
no arbitrary model target, generic credential/env read or retroactive revocation.
The consuming trusted driver must actually support the reserved integration and
isolate its child; this is not general Bubblewrap realization or a relying-service
freshness/expiry protocol. The original grouped source Process fixture validates
stale rotated grant refusal, collision refusal and real proof-bearing child with
ordinary ToolFinished/source settlement (held source association remains fixture-only).
Process regression exercises cancellation during the final fence. Final Process
**7/7**, adapter Process **27/27**, Vault **1/1**, Sandbox **4/4**, Host **16/16**,
strict affected all-target/all-feature Clippy, workspace all-target/all-feature
check and scoped fmt/diff passed. Linux runtime qualified; no Windows-native
runtime or production containment claim. The earlier broad Store failures remain
recorded above, not rerun here. No new production source admission, raw key
projection, socket/file delivery or public RPC.

Interrupted source-effect custody recovery now reuses the original settled Run's
immutable Turn projection when ToolFinished is absent. `SandboxToolTerminalRef`
distinguishes the actual numeric ToolFinished sequence from the original interrupted
Turn node; release facts retain only that closure identity and the factual physical
outcome, with existing numeric receipt encoding unchanged. The exact original call,
effect, execution site, Interrupted status, absent output and unique membership are
verified against the settled non-completed Run result. Running or pending-attachment
state is not closure; exact settled attachment conflict is supported. No new ToolFinished, inferred Process exit,
second journal or Run-hazard acknowledgement. Current external disclosure and
permanent physical quiescence/no-start proof are still independently required;
Unknown retains the original complete source claims. The existing release transaction
advances Sandbox rev once for settled write-capable effects, with lookup-only replay.
Exclusive owner startup compatibility permits held source-bearing unresolved Runs
only when each such Run has original journal-linked source custody for its exact
Agent/Sandbox and Store scope. Original Store recovery settles the Run; compatibility
never authorizes a new effect. Direct/staged backup validation remains quiescent-only,
open admission/unowned associations remain denied, and missing SourceDriver stays
recovery-required before physical inspection. Extended existing grouped Process
regression exercises loss before ToolFinished, exclusive Store reopen, Unknown,
missing-driver refusal and exact interrupted custody release without changing original
journal/Turn or broader inspection hazard. Terminal-linked recovery and lookup-only
replay across degraded reopen remain supported. Final Sandbox **4/4**, checkpoint
**4/4**, source barrier **1/1**, Host **16/16**, strict affected all-target/all-feature
Clippy, workspace all-target/all-feature check and scoped fmt/diff passed. Earlier
broad Store failures remain recorded, not rerun. Production physical proof acquisition
and whole-Run hazard reconciliation are distinct.

Native filesystem physical completion now belongs to the actual blocking worker,
not the async result awaiter. The existing non-cloneable `SourceMutationBarrier`
owns one cheap SessionStore reference; `SandboxEffectLease` uses that same Store
owner rather than a second reference. No new lease type, registry, journal or schema.
`PreparedSandboxEffect::admit_with_authority` uses the original admission/claim
transaction and transfers capability, live policy and owned lease together; existing
async Process handoffs and checkpoint custody reuse that owner. The concrete native
worker records its original positive quiescence or Unknown before it releases the
live authority and returns. Dropping the awaiter no longer drops worker settlement
custody or the Store owner. Caught executor panic is Unknown, never inferred success;
actual process loss or failed physical proof commit still leaves unresolved custody.
The grouped native Host regression pauses an actual staged write through the existing
artifact reservation seam, drops its awaiter and verifies live source exclusion and
withdrawal waiting on the real worker. The worker completes, records its proof and
releases authority; the original journal recovers an Interrupted Turn after reopen
and consumes that proof without external reinspection or rewriting the tool receipt.
Ordinary ToolFinished/missed-hook recovery and Git exclusions remain exercised.
Final source barrier **1/1**, construction receipt **1/1**, checkpoint **4/4**,
Sandbox **4/4**, Host **16/16**, strict affected all-target/all-feature Clippy,
workspace all-target/all-feature check and scoped fmt/diff passed. Earlier broad
Store failures remain recorded, not rerun. This is native-worker completion,
not arbitrary Process containment, crash-time
private artifact cleanup or automatic whole-Run hazard acknowledgement. The source
bearing association remains fixture-only. Shared barrier/result API no longer needs
borrow lifetimes, allowing other trusted workers to retain the real owner.

Ordinary source Process launch now uses the same actual OS spawn/attachment
fence as the Vault projection. `SandboxEffectLaunch::with_source_authority`
reuses the exact original intent, binding/grant/writer observations, complete lease
pin and live ToolBinding/source authority transaction; Vault adds its independent
projection check inside that same boundary. Revoke/regrant after initial claim
cannot authorize the old launch. `admit_with_launch_authority` transfers the
original launch and settlement custody to the real worker. `run_source_process`
is a trusted finite noninteractive consumer of the same PipeProcess owner:
its local result-await cancellation token does not cancel the parent Turn, and
loss of the awaiter cannot abort the original wait/stop/reap and proof settlement.
Return the factual Process receipt (or definite/uncertain launch refusal) separately
from the source proof result. Positive proof is recorded before ordinary ToolFinished
release; no receipt is fabricated if the result is lost. Proof refusal/panic leaves
Unknown custody. A known exit/group scan alone is not proof; the reviewed driver
must independently establish permanent source quiescence. Existing interactive and
Vault start APIs still return explicit custody, not automatic terminal settlement.
Grouped Process regression exercises grant revoke/regrant between claim and spawn,
no-start proof settlement, actual successful terminal with refused source proof,
and dropped awaiter after a real fixed single-child workload enters; it observes
cancellation and durable quiescence, reopens the interrupted Run and reuses the
proof without rewriting history or acknowledging broader hazards. Sandbox **4/4**,
Vault **1/1**, Host **16/16**, strict affected all-target/all-feature Clippy,
workspace all-target/all-feature check and scoped fmt/diff passed. Earlier broad
Store failures remain recorded, not rerun. No schema, second Process/Job owner
or source-bearing admission change. Runtime loss and failed
proof commit still require reconciliation; production containment remains separate.

Git capture and dirty restore now share explicit private-index scratch custody.
The original Prepared descriptor still owns the operation. `PrivateIndexes` creates
its private directory once and, on platforms with verified private files, syncs a
small sibling ownership marker containing the prepared identity and exact parent/
directory physical identities before Git writes any index. This is external artifact
ownership evidence only, not a new operation ledger, grant or completion record.
Successful execution explicitly removes the known scratch files and directory before
publication/retention; failed subprocesses leave custody for authorized recovery, not
recursive Drop cleanup. Read-only inspection and final revalidation require both
scratch and marker absent. Abandonment of unpublished capture/restore verifies the
original descriptor and exact repository, reconciles only the protected namespace's
known regular single-link index/lock files, syncs removal before retiring the marker,
and reuses the existing conditional ref or exact worktree cleanup. Replaced directory,
foreign content, malformed/missing marker, unaccounted alias or still-live Git writer
is not deletion authority. The independent host must guarantee the original namespace
remained protected and exclude surviving writers; this is not cryptographic protection
against hostile same-UID code. The pre-marker creation gap, legacy unmarked scratch,
partial/changed checkout and unsupported private-file platforms remain conservative
Unknown. No descriptor/schema or dependency change. Existing grouped real Git
capture/restore regressions inject failure after an actual private-index write or
checkout, verify refusal of same-mode replacement and foreign entries, preserve the
real HEAD/index/files, and settle the exact marked scratch through original abandonment.
Final Git repository **32/32**, Git library and doc tests, Host **16/16**, strict
Git/Host all-target/all-feature Clippy, workspace all-target/all-feature check and
scoped fmt/diff passed. Earlier broad Store failures remain recorded, not rerun.

Unpublished partial Git restore abandonment now uses the shared physical tree
verifier. Original locked detached registration, exact parent/repository and base
index, absent unresolved index lock and independent protected private-destination
custody remain prerequisites. Enumerate bounded actual namespace without following
links or depending on Git's untracked enumeration: every directory is an expected
ancestor or empty unchanged gitlink, every leaf belongs to the captured tree, and
missing leaves are permitted only for unpublished abandonment. Partial files must
match raw captured blob bytes; complete trees retain existing Git normalization and
mode semantics. Complete publication/revalidation and published retirement still
require the entire captured tree. Unexpected empty directories, ignored content,
changed bytes/types, nonempty gitlinks, invalid index and uncertain registration
remain fenced. Reuse existing exact worktree removal, scratch reconciliation and
Prepared release; no new descriptor, schema, effect or replay. Host must guarantee
the private candidate stayed unpublished/protected and exclude surviving writers
and unaccounted aliases. Legacy unmarked scratch, truncated/converted partial file
content without exact byte proof and ambiguous registration remain Unknown.
Grouped real Git regression checks actual partial checkout from captured index,
changed leaf/foreign empty directory refusal, exact abandonment/replay (including
after anchor retirement), and refusal of missing leaf on published retirement.
Final Git repository **32/32**, Git library/doc tests, Host **16/16**, strict
Git/Host all-target/all-feature Clippy, workspace all-target/all-feature check and
scoped fmt/diff passed. The initial focused run reached an obsolete fixture assertion
expecting the partial candidate to remain; updated the assertion and retained replay
after anchor retirement. Earlier broad Store failures remain recorded, not rerun.

Metadata-only final source detachment now uses the original `sandbox.sources.set`
mutation owner. Trusted `sandbox_sources_detach_final` is its final-null specialization,
not another RPC or durable operation. Exact sole binding, Project writer, open Sandbox,
CAS, no retained Agent binding or known shared open layout, complete source-set
exclusion and legacy run/hazard quiescence precede physical verification. The original
immediate transaction holds the independently approved verifier guard through commit.
`source_git::detach_final_source` uses the actual registered Git driver, an independent
whole-source fence and approved `GitSourceFreeLayout`. Existing cwd/root must be the
same canonical private empty directory, disjoint from the exact old checkout and Git
administration/backing directories by path and identity. Host must exclude aliases,
mounts, other writers and ambient source mappings; pins are not authority. No delete,
remount, changed layout, Agent admission/rebind or additional receipt. Normal unverified
final removal still refuses. Exact current-rev empty no-op skips verification, stale
rev conflicts, reattach mints a fresh binding generation. First-source attachment also
checks exact shared cwd/root reservations. Existing grouped Store/Host regressions
cover refusal for retained Agent, live source custody, shared layout, stale rev,
wrong physical identity and nonempty root; real detach and reattach leave Git HEAD,
index and files unchanged. Final Sandbox **4/4**, Git repository **32/32**, Git
library/doc tests, Host **16/16**, strict affected all-target/all-feature Clippy,
workspace all-target/all-feature check and scoped fmt/diff passed. Earlier broad
Store failures remain recorded, not rerun. This is only the already-source-free
layout case; actual materialization removal/replacement still requires Prepared physical effects. Lower
017 mount/Bubblewrap convergence remains frozen and untouched.

Multi-source native filesystem realization extends the original live approval,
registered NativeFilesystemDriver and SourceFilesystemRoute rather than creating
another policy/execution owner. NativeSourceApprovalSpec now carries the exact
relative-path base and bounded named NativeSourceDirectorySpec set (including each
root's original private-artifact registry). One read guard owns the full canonical
approval and actual pins; revoke waits for the admitted worker. Original whole-root
single-source physical/policy encoding is retained; disjoint named direct children
use a framed whole-set digest. No parent/ambient capability for child layouts.
NativeSourceRoot is a reusable physical observation plus effective binding, not
an authority. ApprovedSourceLayout pins the exact narrowed set through the original
CapabilitySet backend, checks canonical root and object identity, rejects duplicates,
and is compared against the complete actual effect grant and Sandbox layout before
admission. Whole-root grants remain forbidden on a multi-binding Sandbox. Git resolver
checks current Store policy and exact named binding set before inspecting each approved
checkout, retains all repository pins until capability construction, and excludes Git
administration across the selected roots (rejects roots overlapping administration).
Read effects narrow all roots to RO; mutating effects expose only the permitted modes,
require at least one writable source, and claim every exposed source including RO roots.
No arbitrary nested/root mapping, implicit ambient parent access, lower mount changes,
new source-bearing admission or new persistence. Physical alias/mount/external writer
exclusion remains independent host authority. Updated the unreleased host approval
constructor and resolver to the common set form; no parallel single-root executor.
Grouped existing native regression uses actual sibling Git checkouts (generic native
variant without Git), verifies mixed RO/RW ceilings, denial of parent/unapproved sibling,
Git administration and escaped path, per-root source barriers and dropped-await worker
settlement/recovery through original Turn. Final non-Git native **1/1**, Host
**16/16**, strict Host all-target Clippy with all features and source-effects-only,
workspace all-target/all-feature check and scoped fmt/diff passed. Earlier broad
Store failures remain recorded, not rerun. Existing single-root physical encoding
remains compatible; general multi-source Process containment and host provisioning
still open.

Durable native artifact custody composes the existing adapter FileStore, registry
cache and lower exact private-artifact owner, not another ledger. A bounded private
`.source-owned-v1` namespace discriminator selects deferred source-owner recovery;
legacy ambient open refuses that same persistent namespace (including after cache
loss), and a source opener cannot adopt nonempty unmarked ambient records. Original
FileStore root digest/record format remains unchanged. `open_source_artifacts`
provisions in separately protected, canonical disjoint private state; recovery-only
`reopen_source_artifacts` requires the existing marked namespace. Missing or unsupported
state cannot become empty/volatile custody. Opening never reconciles source files.
`NativeSourceDirectorySpec::durable` composes the actual artifact registry with trusted
approval; custom providers can still supply the original Registry contract. Native
worker keeps the narrowed ApprovedSourceLayout through completion and checks that
writable private-artifact records are retired before recording positive source proof.
A factual successful ToolOutput survives unresolved artifact custody (Unknown).
`GitNativeSourceResolver::recover` uses the original journal-linked recovery owner,
typed registered native driver, original trusted-host filesystem intent, exact
claimed named roots, independent quiescence/namespace guard and the actual registered
Git driver/pins. Normal preparation and recovery share Git administration exclusions;
recovery refuses unexpected RO records or records overlapping excluded administration.
No arbitrary source file deletion, replay, replacement effect, new journal receipt or
Run-hazard acknowledgement. The original lower artifact reconciler uses exact durable
records; all writable records must retire before source release. Independent physical
and provider authority stays held through settlement, including failure. The host
must know the actual original durable artifact state namespace and exclude all surviving
workers, aliases and external writers; marker/empty registry alone is never quiescence,
no automatic policy reconstruction or proof from a wrong pre-provisioned namespace.
Unsupported private-file platforms remain denied; lower mount convergence unchanged.
Grouped adapter regression drops/reopens the actual durable registry, refuses legacy
automatic cleanup and reconciles an exact stage record. Existing native regression
now uses real durable namespaces and actual mutation lock instead of test-only
pausing Store. Under original source custody it simulates an interrupted Stage
finalization, verifies successful ToolFinished with Unknown custody, missing namespace
refusal, exact cleanup preserving unowned lookalikes and target contents, and terminal
replay. Existing detached worker/reopen settlement remains exercised. Final artifact
owner **8/8** (also green within adapter library run), non-Git native **1/1**, Host
**16/16**, strict Adapter/Host all-target/all-feature Clippy, source-effects-only Host
Clippy, workspace all-target/all-feature check and scoped fmt/diff passed. Broad
adapter library **254/255**: unchanged `job_tools::tests::skipped_node_read_does_not_wait_for_sibling`
fails the `finished.content.ends_with(" unchanged ack=all released=true")` assertion
both in the full run and isolated rerun. Parent baseline not rerun; do not claim this
failure pre-existing or the adapter suite fully green. Previously recorded Store
failures not rerun. This does not claim a real process crash at every boundary or
production Bubblewrap containment.

Trusted Git native approval provisioning now resolves the original current Store
bindings rather than requiring a copied complete binding payload or a prior grant.
`sandbox_grant_sources` checks Project writer, exact canonical open Agent/Sandbox,
actor Submit, exact expected Sandbox rev, bounded nonempty unique named selection
and live SourceDriver compatibility in one read transaction. This is trusted host
input only; caller must already independently authorize source metadata. No raw
locators added to ordinary metadata responses and no grant written. The generic
`NativeSourceApprovalSpec<D>` reuses the original subject/generation/base fields;
`GitSourceApprovalDirectory` carries independently approved exact location,
binding revision and access. `GitNativeSourceResolver::provision_approval` verifies
complete selected bindings, exact named layout, modes, registered Git implementation
and physical identities before provisioning durable artifact namespaces. It retains
Git pins through original NativeSourceApproval construction, checks the actual pins
and rereads the exact current Store observation before returning the live revocable
approval. The caller transfers independent host authority into that approval, not a
copy of persisted grant evidence. Existing explicit grant CAS remains the only
publication owner and revalidates actor and binding generations. No auto-activation,
new registry, persistence, or physical source mutation. Host must still independently
exclude mounts/aliases/external writers and own the decision; no automatic discovery
of authority or public protected metadata endpoint. Grouped existing Store/Host
regressions cover denied manager, stale revision, duplicate selection, wrong physical
pin, no artifact state on these refusals, actual two-source approval and subsequent
ordinary grant/route/recovery. Generic non-Git approval API remains usable.
Final Sandbox **4/4**, non-Git native **1/1**, Host **16/16**, strict Store/Adapter/Host
all-target/all-feature Clippy and Host source-effects-only Clippy, workspace
all-target/all-feature check and scoped fmt/diff passed.

The prior adapter failure was a stale test assertion: finite-Job ACK receipts append
the canonical provenance suffix. The grouped skipped-node test now checks the exact
ACK portion and parses/verifies the existing provenance fields; idempotent ACK and
nonexistent explicit stream refusal remain unchanged. No Job runtime change.
Isolated ACK regression and complete adapter library **255/255** passed. Previous
Store-wide legacy failures were not rerun.

Finite Vault proof-bearing Processes now reuse the exact ordinary Process
launch and worker settlement owners. A statically selected private projection
callback composes the one-shot spawn token, original source/tool/Store fence
and actual signing-provider guard. Both interactive start APIs and both finite
run APIs share the same spawn preparation and cancellation logic; no extra
runtime policy dispatch, separate task owner, dependency or durable schema.
`run_source_process_with_vault` retains the original source lease through
wait/stop/reap and deferred physical settlement, including lost awaiters. The
existing `SourceProcessCompletion` keeps factual Process receipts and source
quiescence results separate. The finite path refuses stale Vault grant and
reserved-env collision without spawning or inspecting a nonexistent terminal.
Existing interactive Vault success path remains exercised. Grouped real Process
regression now loses the finite Vault awaiter after a fixed child verifies the
proof and signals entry. Provider withdrawal remains future-only and cannot
release that child's source claim; awaiter loss cancels only the execution,
not parent Turn. Original worker records quiescence and interrupted Turn
recovery uses it without reinspection, rewriting receipt or acknowledging
broader Run hazards. Driver proof is still independently required; the fixed
single-child fixture is not general containment. Interactive settlement stays
explicit, runtime loss/failed proof commits remain recovery cases. Socket/file
and other provider integrations remain distinct; no lower mount convergence
change. Standalone effectful Sandbox construction still requires a genuine
Project-owned receipt scope, not a synthetic Agent audit origin.
Final Host **16/16**, strict Host all-target Clippy with all features and
source-effects-only, workspace all-target/all-feature check and scoped fmt/diff
passed. Unchanged Store/adapter suites were not repeated.

Standalone versioned Sandbox creation now consumes the actual shared construction
owner. Schema v60 widens the original immutable audit/receipt table to accept either
its existing Session foreign key or a canonical Project origin for construction;
the migration preserves legacy audit sequence/data and recreates the same replay and
unique Prepared identity indexes. No additional operation ledger or fake Session.
Project receipts omit Agent origin fields, carry the exact candidate Sandbox,
authenticated creator/request/fingerprint, writer epoch, layout digest and independently
retained baseline SourceSet + original Restore descriptors. The common claim,
complete-set source barrier, inspection validation, fenced publication and reconciled
abandonment primitives are reused. Existing Agent/checkpoint receipt encodings and
legacy security audit mapping are retained; Project security audit contains only
redacted operation/state. One atomic publication inserts just the fresh Sandbox and
its source bindings and transitions the original receipt Applied. The exact current
Project authority, writer epoch, fresh layout, source/schema compatibility and
candidate identity are rechecked at publication. Replay uses the original result;
resume inspects the original descriptor without reselecting versions or executing
again. Abandon uses the original Rejected receipt; no physical retry or Applied
cleanup. Git host shares materialization planning, execution, proof and cleanup with
checkpoint restore; independently authorized live whole-set fence still spans commit.
Original Applied standalone provenance now participates in closed-Sandbox retirement.
Grouped real Git lifecycle tests force failed publication after both materializations,
prove no Agent/Session/visible Sandbox was created, recover across restart (missing
driver refuses), replay, close and reconcile the original retained layout, and
abandon a no-effect unresolved candidate. Existing receipt regression checks exact
legacy audit fact preservation through migration. Broad Store library **239/244**:
the exact same five earlier failures (legacy Agent shell disabled Job subscription,
v38 principal downgrade, v35 remote-start downgrade, remote-view reconnect and v34
remote-view downgrade); all other Store tests passed, including construction,
migration, source custody and backup/restore qualification. Final Host **16/16**,
strict Store/Host all-target/all-feature Clippy (after redundant-borrow cleanup),
workspace all-target/all-feature check and scoped fmt/diff passed. This is the retained-version
fresh Project baseline case, not mutable parent derivation, unversioned baseline
capture, effectful replace/remove, public RPC or source-bearing execution admission.

Same-Project mutable parent Sandbox derivation now uses the same v60 Project
construction receipt, source barrier, inspection validation, publish and abandon
owners. `SandboxCreateFrom::{Baseline,Parent}` and borrowed `SandboxCreateSources`
select the exact retained anchors or original versioned parent bindings; existing
baseline JSON/fingerprint remains compatible. Parent lineage and exact open parent
revision, complete nonempty required binding set, Project writer, legacy layout
quiescence, fresh destination and compatibility are checked before planning, at
claim and publication. Derive requests include the exact parent in their replay
fingerprint. No public checkpoint, Agent, Session, extra receipt stage or ledger.
Core `SourceOperationKind::Derive` and Git recovery schema 4 preserve old schemas
1–3. One Git descriptor fixes the original capture observation/identity and exact
reserved destination before either effect. Driver reuses private-index capture,
verifies retained deterministic snapshot, and composes existing RestorePlan
materialization using the outer descriptor's stable worktree marker. No new plan
or capture on inspection/recovery; capture-only or partial child is Unknown.
Abandon/retire removes only the original child first, then its exact private
capture retention. When retention is already absent, require target and original
marked registration absent before release; no prune or guessed cleanup. Parent
HEAD/index/content remain unchanged; live independent whole-set physical and
provider authority remains mandatory, including backing custody. Parent logical
close is allowed once quiescent, but retained children (including closed awaiting
cleanup) block physical parent retirement and structural binding edits. Derived
binding edits are held until effectful structural custody exists. Publication
retains exact parent lineage and original Applied provenance; retirement uses
same registered driver and existing closed-Sandbox owner. First realization
supports nonempty all-required same-SourceRef isolated Git parent sources; mixed
or ephemeral/source-free parents and alternative new-backing source identities
remain held rather than guessing a baseline policy. Native COW drivers may reuse
the core operation and Store contract with explicit compatible semantics. No DB
schema change. Focused real Git capture-only failure regression refuses retry,
protects foreign target and releases exact original retention after proven absence.
Expanded existing Host lifecycle derives from dirty linked parent, tests partial-set
abandonment, failed publication/restart/resume/replay, no public checkpoint or
Session, unchanged parent HEAD/index, independently changing parent contents and
retained child/parent retirement ordering. Final validation: core source contracts
1/1, Git 33/33 (library and doc targets also passed), construction receipts 1/1,
Sandbox owners 4/4, Checkpoint owners 4/4, Host 16/16; strict affected-crate
Clippy, workspace all-target/all-feature check, scoped fmt and diff checks passed.
The earlier broad Store result (239/244, five recorded legacy failures) was not
rerun.

Effectful removal of one originally constructed source is now a trusted realization
of sources.set(name,null). Uses the original immutable Applied restore/derive
descriptor, not a fresh delete/materialization plan, and the existing source
coordination owner. A reserved release claim identifies the exact Sandbox CAS
revision and original selected descriptor; the whole old source set stays
retained/fenced until settlement. No new schema, receipt ledger or driver operation
kind. Read-only authorization/physical preflight before claim; recheck exact
Project writer, open Sandbox, complete original bindings, quiescence, layout and
dependencies before release and before publication. A failed effect/commit retains
original rows and hazard; explicit same-revision recovery verifies the original
release, including proven absence, without re-materializing. One shared binding
mutation publication helper advances Sandbox rev once and emits sources.changed;
the release uses a stable original-descriptor fact identity and released=true.
Later closed retirement selects the remaining original descriptors only after
verifying exact release facts for absent names. Legacy metadata-only deletions are
not physical release proof. Ordinary metadata mutation refuses managed
construction changes that would lose original custody. Parent retained children
and shared open materializations remain fenced. First concrete Git realization
requires an unused Sandbox, disjoint private named children, unchanged cwd=root,
independently held complete physical/provider fence, exact original selected
checkout (or proven absence); verifies retained siblings by identity, not content,
and releases only selected worktree plus its own derived retention if applicable.
Final removal keeps the empty original parent directory; no root deletion or Agent
admission. Prior CAS revision conflicts; ordinary current-rev absent-name null
remains a no-op. New materialization attachment/replacement, bound-Agent removal,
whole-root removal and legacy ambiguous custody still need explicit handling.
Grouped existing Host lifecycle exercises a real derived source release, failed
publication after physical removal, restart/wrong claim refusal, successful
reconciliation preserving independently edited sibling, remaining subset
retirement and final-source empty parent. Final construction receipts 1/1,
Sandbox owners 4/4, Checkpoint owners 4/4, source barrier 1/1, Host 16/16;
strict Store/Host all-target/all-feature Clippy, workspace all-target/all-feature
check and scoped fmt/diff passed. Earlier broad Store 239/244 not rerun.

Effectful attachment of an independently retained version uses the original v60
Project-scoped construction owner with a private SandboxAttachment candidate
and exact old Sandbox CAS, writer, layout, full original bindings and incoming
anchor. One new Restore descriptor is claimed in the existing Prepared receipt
before effects; same old+incoming SourceMutationSet excludes participating writers.
Explicit resume inspects, never replans; abandon reconciles the exact private
unpublished candidate. Applied replay matches the original authenticated request,
Sandbox revision and anchor. No schema, new driver operation or parallel ledger.
Publication atomically inserts the new binding at the next Sandbox rev, advances
the existing source CAS and emits sources.changed with opaque Prepared provenance;
same transaction marks original receipt Applied and releases the barrier.
Managed mutation/retirement now resolves exact Prepared descriptors per current
binding. Rev-1 bindings retain initial construction identity; later attachment
bindings resolve the original immutable claim by their exact changed fact and
unique Prepared index, not by name or path. A reattached old name must have the
prior original descriptor's release fact. Managed release and closed retirement
support heterogeneous retained descriptors; the older homogeneous
sandbox_restore_preparation view still validates one PreparedSourceSet.
Shared read-only managed layout observation and original claim lookup reused.
Concrete Git attachment requires nonempty already-managed unused open Sandbox,
private named-child layout, cwd=root, complete independently approved old+incoming
locations, absent target on first planning, sibling identity (not unchanged
content) and held physical/provider authority through settlement. Existing
restore, inspect, publish and private cleanup primitives reused. No implicit
materialization of ephemeral or unversioned inputs, bound-Agent mutation,
first-source attachment on an empty layout or replacement of an occupied name.
Those require their own exact reservation/publication semantics, not a fake
fresh Sandbox or a destructive remove+attach presented as atomic replace.
Existing grouped real Host lifecycle exercises same-name reattachment after
proven release, abandoned private candidate, failed publication/restart,
no new execution on replay, missing-driver refusal, edited sibling preserved,
new binding revision and mixed Restore/Derive closed retirement. Final construction
receipts 1/1, Sandbox owners 4/4, Checkpoint owners 4/4, source barrier 1/1,
Host 16/16; strict Store/Host all-target/all-feature Clippy, workspace
all-target/all-feature check and scoped fmt/diff passed. Earlier broad Store
239/244 not rerun.

Versioned replacement of an occupied managed source reuses the SandboxAttachment
receipt with an explicit replace selection (old attach encoding/fingerprint
unchanged). Original old binding set and provenance plus incoming Restore
descriptor are claimed before any effect. Complete old+incoming identities share
one barrier; admission count is the resulting named count, not the temporary
union of backing identities. No new schema, ledger or driver descriptor kind.
One publication removes the exact old binding generation, inserts the new at
next Sandbox rev, records incoming Prepared provenance and old release identity
in the same sources.changed fact, marks Applied and settles the barrier.
Existing per-binding lookup and later retirement require exact prior release;
no intermediate visible remove/attach. Git read-only planning admits an occupied
destination only after verifying the exact releasable original checkout; verifies
incoming independently retained version and both independently approved origins.
First effect releases original with existing restore/derive cleanup, then
materializes the exact new Restore descriptor. Old private derived retention
cannot serve as the incoming anchor. Publication checks exact incoming checkout,
absence of old registration/marker and old derived retention/scratch (same
common repo allows only the verified new registration). Normal resume is
inspection-only; untouched original with no incoming registration can be
abandoned. Explicit post-release continuation requires target and incoming
registration/marker absent, reconciles exact old release, verifies positive
incoming absence again, then executes the original descriptor under a newly
authorized complete-set fence. No automatic retry or rejection after release;
ambiguous or partial incoming effects stay held. No post-publication old-tree
edits discarded. First concrete path remains unused private named-child layout,
cwd=root, same destination, no unaccounted aliases/dependencies or external
writers; independent old disposal + incoming metadata/materialize authority
mandatory. Grouped real Host lifecycle covers distinct third backing at
two-name limit, changed old refusal, untouched abandonment, actual gap,
inspect-only/unsafe-abandon refusal, explicit continuation, failed publication,
restart/resume/replay, prior derive retention released, sibling edits preserved,
mixed-origin retirement, same-common-repository replacement and final release.
Final Git 33/33, construction 1/1, Sandbox 4/4, Checkpoint 4/4, source barrier
1/1, Host 16/16; strict Git/Store/Host all-target/all-feature Clippy, workspace
all-target/all-feature check and scoped fmt/diff passed. Earlier broad Store
239/244 not rerun.

First-source attachment into an empty Sandbox reuses the existing Project
Prepared attachment receipt and original Restore descriptor. Empty old sets
add exact tool-root/cwd layout scopes to the same durable source coordinator
claim, independent of incoming backing identity and without consuming named
source slots. Scope keys are separately namespaced hashes of the Store-known
paths; physical aliases, ancestry, mounts and cross-Store writers still require
the independent host fence. Nonempty old receipts retain their existing scope
encoding. Empty layout observation requires unused open Sandbox, no retained
Agent or Session at either exact path, no open alias/dependency or closed
retained layout, current writer and legacy run/hazard quiescence. Shared
layout admission checks reject reservations in normal Sandbox creation,
structural metadata mutation, closure, ambient Agent binding and execution.
Legacy ambient selection also refuses exact source-bearing layout aliases
across Projects after successful first publication. Recheck the original
layout/revision and complete claim through the same final transaction; no
new reservation table, migration, operation kind or ledger. Recovery derives
exact layout scopes from the immutable original empty layout and reclaims
the original source hazard, never a new plan. Abandon settles that same
reservation only after exact unpublished candidate reconciliation. Managed
materialization provenance now permits absence of an initial restore/derive
receipt, requiring exact attachment provenance for each later binding; rev-1
legacy bindings without original receipt remain unsupported. Managed
attachment history prevents metadata-only custody loss even after final
release. Git reuses existing named-child layout and restore checks: private
canonical root, cwd=root, no foreign entries and absent target on initial
planning, independently authorized whole-layout physical fence mandatory.
Existing grouped real Host lifecycle now covers pristine empty Sandbox,
foreign entry refusal, competing first attachment from another backing,
blocked closure/alias/legacy Agent creation, untouched abandonment, failed
publication and restart/missing-driver recovery, exact replay, subsequent
replacement/removal, reattachment and closed retirement without an initial
construction receipt. The stronger open-layout alias gate intentionally
changes old fixture assumptions: checkpoint regression now asserts early
ambient rejection; Process/native fixtures publish their fixture-only source
layout after ordinary source-free journal admission. Broad Store 231/244
initially: the five unchanged legacy failures, one old alias expectation and
seven ENOENT child spawns after a concurrent focused rebuild replaced the
test binary. Corrected alias regression 1/1, stable-executable coordination
24/24 resolve all eight new failures; combined coverage 239/244, not a
single all-green run. Host 14/16 initial (two old fixture-order assumptions),
corrected Process/native tests 2/2; grouped Git lifecycle passed. Strict
Store/Host all-target/all-feature Clippy, workspace all-target/all-feature
check and scoped fmt/diff passed.

Explicit replacement continuation now also reconciles an exact unpublished partial
incoming checkout. Reuses the original Prepared receipt and whole-set fence,
existing exact restore inspection/partial cleanup and the predecessor-release
proof shared with final publication. First verify incoming registration and
prove original old registration and private derived retention/scratch absent.
An exact completed incoming checkout is retained, not destroyed/recreated.
Otherwise existing private cleanup accepts only proven original contents,
registration and scratch; retry the original descriptor only after positive
absence of target and registration. Foreign entries, modified/truncated leaves,
ambiguous registration/scratch and retained predecessor remain held. Normal
resume remains inspect-only; unsafe post-release rejection remains denied.
No new schema, operation or recovery state machine. Existing real grouped Host
lifecycle exercises the post-release gap, an exact partial candidate (fixture
omits an expected leaf), foreign entry refusal/preservation, explicit cleanup
and continuation, failed publication, completed candidate retention and restart
inspection/publication. Host 16/16, Git 33/33, strict Git/Host all-target/all-feature
Clippy, workspace all-target/all-feature check and scoped fmt/diff passed. Broad
Store not rerun; previous combined 239/244 remains the recorded result.

Trusted minimum Process containment now has one Agent-neutral owner:
aw_process::ContainmentRequirement::{BestAvailable,ClosedDescendants}.
Process::spawn_with_containment refuses an unsupported minimum before entering
the launch fence/lane or invoking OS spawn, with factual ContainmentUnavailable;
existing spawn defaults to BestAvailable. The current Windows suspended Job
backend is the only existing closed-descendant backend; Direct Unix group
containment (including Linux) cannot satisfy the strict requirement. No fallback,
no stronger backend promotion and no changes to Occupancy or stop evidence.
PreparedPipeLaunch carries the minimum by value through both fenced/unfenced
adapter paths and additional custody. Independent SourceToolAuthority minimum
combines monotonically with the driver's prepared requirement at the single
shared source Process handoff, covering finite, interactive and Vault projection.
Unsupported minimum becomes PipeLaunchFailure::NotStarted and settles the
original Tool effect through its existing journal; no fabricated terminal or
quiescence proof. Ordinary weaker execution remains available only under its
existing trusted host policy and independent physical quiescence requirement.
No mount/pinning/Bubblewrap changes, schema, dependency or new Process owner.
Focused runtime/adapter checks plus grouped Host source-effect regression prove
no downgrade, no launch fence/OS execution on unsupported Unix and original
NotStarted settlement. Windows runtime qualification and strong Linux backend
remain deferred; this is an enforceable policy minimum, not a physical authority
provider or production source-aware dispatch. Shared Process 8/8, adapter
258/258, Host 16/16, source-effects-only Host 2/2; strict affected-crate
all-target/all-feature Clippy, workspace all-target/all-feature check and scoped
fmt/diff passed. Broad Store not rerun; previous combined 239/244 remains.

**Next Phase-3 slice:** integrate exact live source-aware admission with the original
Actor/Turn journal and context/queue gates once the concurrent journal owner is ready.
While blocked, prefer independent production authority/containment or remaining
physical recovery proof acquisition through existing owners; do not open held routes. Independent
production host policy/physical authority configuration, other effectful baseline materialization, broader Run-hazard
reconciliation, general multi-source Process policy, unmarked/ambiguous scratch and non-exact partial
checkout cleanup, remaining production physical authority/cleanup, effectful
bound-Agent structural mutation and other
removal cases, remaining Vault broker/socket/file/other env integrations, persistent provider
configuration, provider-specific protected metadata and checkpoint/Sandbox/Vault host
RPCs remain pending. Store schema v60.
Do not contract v36 Event compatibility tables; Phase 7 owns removal after cross-version drain/restart
evidence.

Current focused evidence for the final Phase-1 cut: the existing Store host state-shell regression now
also exercises a real group ACL grant through `agent_access_set_ref`, and the existing strict headless
frame/capability regression exercises all six Agent-state methods plus provider/Sandbox/owner injection
rejection before port dispatch. Both are green; repository all-target strict Clippy is green. The broader
Phase-1 evidence remains as recorded below.

Current focused evidence: populated **v37 -> v38** Agent-owner seed and **v38 -> v39** principal
backfill remain green; group access/wake/history fencing remains green. The focused **v40 -> v41**
Sandbox-owner regression is green: same-layout Agents share one migrated Sandbox, distinct layouts remain
distinct, `/s:0` is seeded for the first Project layout, bound Sandbox close conflicts, and an unbound
fresh Sandbox closes/idempotently replays. The exact-history owner regression remains green after the
generic constructor started auto-binding Sandboxes, and Actor admission remains green. The consolidated
host shell regression now additionally proves trusted `auto` shares the current Sandbox, an explicit
same-Project/same-layout Sandbox binds exactly, an incompatible layout is rejected before Agent
publication, cross-Project `auto` fails closed, and fresh + exact-history redirects land in a second real
Workspace only with an explicit destination Sandbox. The existing host-activation regression is now itself
task-bearing cross-Project end-to-end, proving Prepared custody/publication, stable-principal provider
selection, live activation, exact replay and later non-current close across that boundary. The unchanged
model exact-history regression remains source-Project-local. The focused **v41 -> v42 -> v43** staged-plan
regression is green over a real persistent Store: migration seeding, encrypted blind append, CAS relative
insert, stale rejection, exact-Turn control-intent rejection without an active Turn, edit+reorder, delete,
separate `inputs_rev`, unchanged Agent `rev`, close freeze, no plaintext audit leakage, and exactly one
input-change fact per successful transaction. The host-activation regression now additionally sends a
staged followup through `HostAgentInputs`, observes exactly one second provider Turn, proves Send advances
Agent rev, and replays the same host request without another runtime Input. Existing
`jobs_send_same_turn_steer_is_custodied_segmented_and_applied_once` and interrupt counterpart remain green
after the transactional AuthoritySteer accept refactor. The exact-history fork regression now additionally
proves source -> fork -> refork Turn provenance preserves the original canonical Agent, Turn, actor and
timestamp without copied nodes, and verifies `llm.attempt_settled` stores canonical Agent/Turn attribution.
The paged Agent-history regression proves explicit `jobs_read` message records expose that provenance while
the default/latest result path remains unchanged. Focused finite-provenance evidence is also green: the
mixed exposure regression proves the immutable reservation event stores canonical Job/Agent/Turn/actor;
the existing contextless explicit-owner Job regression proves adapter provenance derives from the exact
bound Agent + immutable TaskIdentity; the bounded receipt regression proves canonical attribution is never
silently truncated; and the existing Process close-stdin + terminate regressions prove durable
`ModelProcessFact` and reduced model receipts agree on canonical Agent/Turn/actor while retaining the
existing no-PID/program/env disclosure boundary. The authoritative Agent-exposure rebuild regression now
also deletes every Agent projection row after real title/admission mutations and a published finite Job,
rebuilds from `agent_state_current`, proves both Agent snapshots/revisions and original publication positions
are unchanged, proves the finite row survives, proves commit-log cardinality is unchanged, and proves a
second normalization pass is a no-op. `cargo check -p aw-store --tests`, strict aw-store all-target Clippy
and repository fmt are green for this cut. A broader historical
Store sweep is still not claimed here; the previously documented old remote-start/remote-view downgrade
fixtures remain outside this focused Agent/Sandbox cut.
The host-created Agent activation regression now also closes that non-current child through
`HostAgentClose`: the call returns authoritative `closing/held`, the existing worker reaches factual
`closed`, and a later close replay returns the same terminal revision. Root close remains independently
green, and the stable delegated-Agent blocking-provider close regression still proves preemptive active
Turn cancellation/factual child settlement, so both live-owner implementations remain covered without a
second test harness. Existing event-source
coverage now proves receiver retirement clears both root+exact-Turn rules and pending deliveries while
bumping the source Agent once; the host-shell regression proves close invokes retirement atomically.
A real finite shell-Job regression proves `JobRuntime::close_owner` cancels through JobManager, waits for
terminal/quiescent output ownership, then rejects new finite-work admission. The existing stable-Agent
blocking-provider close and create/continue/close regressions remain green after stable close was wired to
that exact runtime handle, proving the composition did not regress active-Turn preemption or normal
terminal settlement. The existing scope-replacement runner-cancellation regression remains green. A new
Actor-owner regression proves trusted host close both withdraws an accepted pre-claim Input as durable
`Rejected` and cancels a genuinely running provider Turn without any model `jobs_cancel` grant, settling
it as Cancelled. The host-shell regression proves terminal close is rejected before a close request,
advances `closing -> closed` once, and replays idempotently. A single root lifecycle regression now drives
a blocked tool-capable root Turn through `RootAgentClose`, including retained JobRuntime closure and
revision-stable replay. The existing headless strict-frame regression remains green with the new live
`agent_close` capability. The host-activation regression now drives the reusable `HostAgentCreator` over
a root Router carrying the local alias and a child `Router::for_actor` facade carrying the canonical
stable principal. It publishes encrypted initial Pending custody atomically with the Agent, executes
exactly one provider Turn, observes authoritative history advance, exact-replays the same create request
without a second provider call/worker, then closes through the shared live registry. The Store-side
regression separately proves no plaintext in queue audit, exact Applied create replay returns the same
Agent, and changed semantics under the same request identity are rejected. A focused provider regression
proves child selection keeps `InvocationIdentity.actor`, personal account owner and payer on the canonical
stable principal. The strict headless frame regression now advertises `agent_create`, invokes the port once
for a valid sealed frame, and rejects an extra `provider` field before the port. The exact-history fork
regression remains green after adding pre-minted candidate IDs, and the older in-memory host-shell
regression still fails task-bearing create before any half-publication because it has no persistent
SecretStore. The strict headless regression now also advertises Sandbox list/get/close, explicitly reports
Sandbox create unavailable, dispatches one valid bounded Sandbox list request, and rejects an extra raw
layout field before the port. The focused v40->v41 Sandbox lifecycle regression remains green alongside
host task create and root close. Root-close and both stable-Agent close regressions remain green.

The user authorized this publication/repin/proceed sequence. Do not tag/release/deploy without a
separate explicit request. Use dotlink---l5 only; never touch `.agents/plans/ux/**`; 017
sandbox/mount/config-v13 remains frozen.

> The dated sections below are preserved implementation chronology. When their old status wording
> conflicts with the snapshot above or the canonical comprehensive handoff, the current snapshot +
> live source + sealed SPEC win.

## LIVE DL-200 R6 shared-Process cross-repo checkpoint — published source, 2026-11-21

The Phase-0 Process ownership cut is now published across both repos:

- AW runtime pin `7c16708...`: `Occupancy`, minimal `aw-process`, weak-Unix Unknown semantics,
  sole async Scope/Child/stdin/pipe/wait/stop/reap/drain ownership, semantic `stop_with`, one
  global drain bound, cancellation/deadline-preemptible interactive writes, and bounded reader
  quiescence that flushes captured partial sink batches before reporting incomplete output;
- AW main `59d67ba...` adds only the focused shared failure-boundary test; `aw-process` is **3/3**
  including `reader_stop_flushes_partial_sink_batch_before_incomplete`, strict Clippy green;
- dotlink source `16475e4` consumes `aw-process`, deletes `src/shell_process.rs` and all
  production `ManagedProcessGuard`/local Child/ChildStdin/stop-tree/drain ownership;
- dotlink `JobCompletion` stores the canonical optional `ProcessTerminal`; definite pre-spawn
  failure has no synthetic terminal. Occupancy projects compatibly as Empty=>no `tree`,
  Live=>`tree="leftovers"`, Unknown=>`tree="unknown"`;
- Live leftovers clear dotlink product `success` without rewriting factual exit/status into a
  generic tool error; weak-Unix escaped descendants remain Occupancy Unknown;
- direct + Bubblewrap Bash converge on non-login/non-profile `-c`; current dotlink main still has
  the historical pre-v0.17.8 30/35 bounded-turn projection. The target v0.17.8 convergence below
  supersedes it with one dotlink-owned 35m horizon / 10m report reserve / 25m command cap policy;
  AW remains horizon-free;
- dotlink product stdin authority/revision fencing remains local, but actual ChildStdin custody
  never leaves `aw-process`; initial stdin is chunked through the shared 64-KiB primitive.

Qualification stayed grouped: final dotlink all-target/all-feature source graph type-checks;
strict all-target/all-feature Clippy `-D warnings`, rustfmt and diff-check are green. The final
v0.17.6-era L5 executable rerun was green: shell filter **134/134** plus child-env **1/1**; Process
filter **18/18** plus its two process-related integration tests; Remote Start/replay **16/16**.
That remains valid evidence for unchanged semantics, but later SIGKILL attribution is amended by
the v0.17.7 audit below.

### Shared Process/release correction — AW + dotlink consumer source implemented locally, publication/platform gate pending

The current audited release tag is **v0.17.9** (`576d0a1`). Its exact `81ef891..v0.17.9` diff has
SHA-256 `1aa632e35d9c…`, identical to the staged candidate already imported into this plan. Its
underlying v0.17.7 Process fix (`64e3bd8`) is *stop a retiring Tokio worker from killing the
sandbox*. Bubblewrap `--die-with-parent` uses Linux
`PR_SET_PDEATHSIG`, whose parent is the **forking thread**, not merely the process. A command
spawned on a Tokio worker can therefore receive SIGKILL when that worker retires even though
dotlink remains alive. This matches the long-running L5 symptom pattern closely enough that prior
"external host SIGKILL" wording is withdrawn: those interrupted compile/link runs are
**inconclusive infrastructure failures**, not evidence of an outside sender and not AW test
failures.

Current uncommitted AW source now implements the sealed correction without sacrificing Tokio's
lightweight scheduling. `aw-process::Process::spawn` is async; Linux non-PTY launch crosses one
private bounded process-lifetime Spawn Facility with one stable lane initially. `Process: Send`
remains an O(n) movable async lifetime; only spawn + exact `DirectScope` attachment runs on the
stable lane. `block_in_place`/`spawn_blocking` are not used as lifetime anchors.

The implementation transfers private RAII `Spawned { DirectScope, Child, pid }`; a vanished reply
cleans the exact scope/child, lane panic poisons future launch admission without exiting the anchor,
and the lane never retires. The runner's absolute execution deadline is reused across Spawn-Lane
queueing + Process wait; a level-triggered cancellation probe is rechecked on the lane immediately
before fork, so stale pre-spawn cancellation creates no ProcessTerminal/StopRecord. Linux
`DirectScope::ready` now uses strict parent-owned non-reaping `waitid` with no ECHILD→pidfd-poll
cleanup fallback. Stop evidence is reconciled against physical exit before causal projection.
Windows source uses `CREATE_SUSPENDED | CREATE_NO_WINDOW` and a private Job termination marker;
`aw-process` contains the async interruptible occupancy-settle path. Native Windows execution is
not qualified on L5 because this toolchain has only the Linux target installed.

The dotlink-specific pieces remain at its edge: caller-vs-connector cancel origin, lifecycle prose,
`by=external` wording and wire projection. An unclaimed signal means only "no recorded shared stop",
never proof of an outside sender. The frozen 017 Sandbox/mount work and future PID-1 backend remain
unpromoted.

### v0.17.8 + post-release dotlink convergence — planned after AW Process repin

The currently audited release checkpoint is exact **v0.17.9 (`576d0a1`)**. Its committed
`81ef891..v0.17.9` diff SHA-256 is `1aa632e35d9c…`, exactly matching the staged candidate previously
audited. The release branch may continue moving, so the future dotlink-main port must still re-diff
from this exact tag before editing. At the actual dotlink-main convergence step, first re-diff
the then-current read-only `release/0.17` from this checkpoint and classify every new delta by
owner: shared Process/Job factual semantics go into AW first; transport/product policy and wire/
operator projection stay in dotlink over AW facts; frozen sandbox/config changes remain deferred
unless separately promoted; relevant tests/docs are reused. Never blind-cherry-pick a release
runtime implementation into main.

The v0.17.8/v0.17.9 dotlink-only bounded-turn refinement is now **implemented locally on dotlink
main against the existing published AW pin**, still as projection over shared Job facts rather than
another Jobs/Process owner:

- one local `RuntimeSurfacePolicy` derived from `ActiveTransports.constraints()`;
- bounded turn = 35m, with 10m reserved for reporting/hand-back, so new command cap = 25m/1500s;
- `sync_hold.is_some()` enables the bounded surface; local-only stdio/HTTP stays uncapped unless a
  transport itself declares a bound;
- one policy source derives server instructions, effective shell ceiling/schema/validation, startup
  warning and near-deadline `jobs_get.next`;
- effective new-command ceiling/transport constraint participates in execution-authority
  fingerprinting; current advisory capability is rebound on every machine construction and never
  rewrites an existing Job's admitted timeout;
- v0.17.9 fixes the advisory clock: `created` remains Job-age/`elapsed_ms` (including product
  queueing), but the runner publishes one absolute `execution_deadline` when it enters Running;
  Queued has no deadline advice and `jobs_get` counts down from `execution_deadline - now`, never
  `timeout_secs - elapsed_ms`. Advice still appears only inside `min(timeout/5, 5m)` on the bounded
  surface and is absent from list/read/ack/cancel and terminal/unknown/cancelling states;
- AW `ReceiptProfile` supplies factual `ts` only for dotlink (`checkpoint_minutes=None`) so generic
  AW checkpoint prose cannot conflict with exact 25/35/10 product guidance;
- if the future shared Jobs adapter blocks this composition, factor only a narrow typed factual
  Job-status projection seam. No rendered receipt parsing, arbitrary callback/plugin, AW clock/turn
  policy, or duplicate dotlink lifecycle state.

The post-release `81ef891` delta plus v0.17.9 refinement is **shared Occupancy correctness**,
not dotlink presentation. Windows `CREATE_NO_WINDOW` can leave transient console/job infrastructure
counted briefly after the main process exits. AW therefore performs bounded post-terminal Job-
accounting settling before publishing pre-cleanup Occupancy: zero at any sample => Empty; query
failure => Unknown; nonzero for the full **uninterrupted** reference bound (<=2s, ~10ms cadence) =>
Live. Cancellation or execution deadline preempts the grace and sweeps immediately; unless Empty
was already proven, the interrupted observation is Unknown and the main physical exit remains
unchanged. `aw-platform-win` owns only the cheap synchronous exact accounting query; `aw-process`
owns the async settle/cancel/deadline race. No conhost/image-name exception and no blocking Tokio
sleep. Dotlink later consumes that shared fact and retains only its `tree`/`success` compatibility
projection.

v0.17.9 (`576d0a1`) also tightens **shared Spawn Facility admission**: when a runner enters
Running it establishes one absolute execution deadline before Spawn Facility admission. A request
queued behind another lane may become stale; cancellation/expiry is rechecked on the stable lane
immediately before fork through a private linearizable launch gate. Stale-before-`Launching` means
no child and therefore no ProcessTerminal/StopRecord/kill claim. Once `Launching` wins, any real
child follows ordinary RAII/Process settlement. Spawn-Lane queueing consumes the same deadline;
pre-Running product queue age does not.

**Local qualification:** `aw-process` 7/7; `aw-platform-unix` 18 executed + 1 explicit cross-UID
ignore; `aw-tools` 126/126; adapter Process 27/27 using the real Nix Bash; focused foreground shell,
shell cancellation, Graph ShellNode cancellation and Graph nonzero-exit smokes all green; root
`aw-cli --tests` type-check green; strict affected all-target/all-feature Clippy, rustfmt and
diff-check green. No Windows target is installed on L5, so no native/cross Windows pass is claimed.

**Dotlink product-policy source checkpoint:** against the current old AW pin, Jobs 121/121,
shared-native 15/15 and Graph 13/13 are green; focused shell queue/timeout/schema tests and bounded-
turn/deadline tests are green; full test graph type-checks; strict all-target/all-feature Clippy,
fmt and diff-check are green. The exact Running/Start checkpoint now establishes the local absolute
execution deadline; local surfaces remain uncapped/quiet and hand-back surfaces derive one
25m/35m/10m policy source.

### Phase-0B compact replay/lifetime checkpoint — complete locally

AW's indexed `policy_admission_current` remains the sole hot replay owner: the immutable replay key,
actor, canonical target, original request digest and revision stay in indexed columns; after a
consumed effect crosses a durable recovery boundary, the full current-row detail compacts best-
effort to a versioned <256-byte never-retry tombstone. Immutable audit retains the full evidence.
A failed compaction leaves the full row and never changes the effect result. Legacy
Consumed-without-Start remains full until Remote Start commits, preserving exact recovery.

Grouped qualification extends the existing policy-admission owner test: the first consume returns
full evidence, explicit post-boundary compaction retains exact identity/target/route, replay cannot
become executable under changed policy/authority, and a fresh admission still succeeds after 8,205
unrelated Session audit rows. AW Remote Start owner tests are 5/5; policy-runtime replay tests 4/4;
root strict all-target/all-feature Clippy, test type-check, fmt and diff-check are green.

Dotlink's existing in-memory `remote_starts` owner now follows the same rule without a new ledger:
full `Mcp`/`JobMcp` receipts retain ordinary TTL, then compact to `RemoteStartReceipt::Compacted`
instead of deleting the authorization-id claim; Unknown is already a payload-free tombstone. Claim
lookup remains HashMap O(1), full-receipt retention compaction is amortized through a FIFO, and
payload-free tombstones do not consume the 4,096 active/full receipt budget. Current disclosure
still gates replay projection: filesystem/shell may return a generic compacted acknowledgement only
under current source/tool disclosure; Job/Graph controls without a retained exact Job ref return the
opaque withheld acknowledgement. Consolidated dotlink `remote_start` tests are 16/16 and strict
all-target/all-feature Clippy/test-graph/fmt/diff are green.

R6 Event/Job capacities remaining in source are live-resource bounds, not lifetime-history limits:
Agent Job Events caps current subscription count; finite Job Exposure counts only current
reserved/published rows in one generation/project; policy/Remote Start limits are per active Turn.
They are intentionally retained.

### Dotlink shared-Process consumer cut — implemented locally against local AW

Dotlink's sole shared Process launch now awaits `aw_process::Process::spawn` and passes the exact
Running/Start deadline plus a level-triggered cloned `JobCancel` through `SpawnControl`. Lane-side
`CancelledBeforeSpawn` and `TimedOutBeforeSpawn` project directly to product cancelled/timed-out
results with `process_not_started=true`; they carry no `ProcessTerminal`, stop evidence, signal or
synthetic Process fact. Definitive OS spawn refusal remains no-Process Failed. Other post-launch/
setup uncertainty remains Unknown as before. The internal old `spawn_failed` boolean is generalized
to `process_not_started`, and shared settlement uses ordinary status settlement when no Process
existed instead of calling `settle_process`.

Focused consumer qualification uses the real process-global Spawn Lane: one test briefly holds the
lane, lets a second Job reach Running and queue, cancels it, and proves no marker command executes,
product status is Cancelled, caller origin is preserved and no ProcessTerminal exists. The timeout
sibling uses the same projection helper without monopolizing the global lane. Against the local AW
checkout, full shell tests are **86/86**, Graph **13/13**, canonical spawn-refusal settlement is
green, full test-graph check is green, and strict all-target/all-feature Clippy/fmt/diff are green.
Validation temporarily substituted local AW paths and restored Cargo.toml/Cargo.lock exactly; the
manifest still pins published `7c16708`, so the current combined source intentionally requires the
future AW publication/repin before an ordinary dotlink build can consume this API.

A real Bubblewrap smoke was explicitly attempted (`DOTLINK_TEST_BWRAP=1`) and reached the installed
`bwrap`, but L5's outer tool sandbox rejects mounting `/proc` with `Operation not permitted`. This is
an unavailable host capability, not a passing/failing Bubblewrap product qualification. AW's generic
`PDEATHSIG` parent-thread regression is green; real-Bubblewrap worker-retirement remains to run on a
host that permits Bubblewrap mounts. Windows-native qualification likewise remains unavailable on
L5.

**Next coherent sequence:** when explicitly authorized, publish AW and repin dotlink to this exact
shared source; re-diff release/0.17 from exact v0.17.9; rerun the already-green consumer gate under
the real pin, plus real Bubblewrap worker-retirement on a suitable host and Windows-native
qualification. After that review, Phase 1 is the next implementation phase.

Author: coordinating design/implementation agent
Owner: @pvl
Updated: 2026-11-21
Source authority host: **L5 only**
Canonical checkout: `/home/pvl/spaces/abird/src/aw`

> Authority order: live source/tests/executed results > direct user instruction >
> active plan/TODO/spec > dated comprehensive handoffs.
>
> The November 15 comprehensive handoff is historical context for the Workspace
> continuation. It is not the current Git-state record.

## LIVE DL-200 checkpoint — original policy ToolCall replay, 2026-11-21

Read `IMPLEMENTATION.md` Phase 0B for the owning contract and unresolved gates.
The existing indexed `policy_admission_current` owner now finds accepted ToolCalls by
immutable `(session, branch, Turn, call ID)` **before** resolving contextual refs or
selecting current policy. The original operation+arguments fingerprint detects changed
request identity, while mutable writer/policy/participation epochs remain admitted
factual evidence. Exact replays retain the original canonical target after reparenting.
A current participant `view` check gates replay lookup; fresh calls still require
`submit` plus the real writer/tool/provider/payer authority. Reusing the same call ID
for ambiguous legacy targets fails closed, and no additional replay ledger was added.

Validation on L5: `aw-store --test store policy_admission` **2/2**; the filtered
production `aw-cli` policy-operation router integration **1/1**; `cargo check`
for AW Store/CLI green; strict affected all-target Clippy **green** after two
behavior-preserving `needless_return` cleanups in the in-flight Unix Process
observation code; policy-owner rustfmt and `git diff --check` green.

### Phase-0B replay payload disclosure checkpoint — cross-host owners composed, uncommitted

Replay identity and payload disclosure are now separate at the correct owners. AW revalidates
current **Session View audience** plus exact **ToolBinding + Actor Envelope source/effect/site**
before asking for a retained remote receipt. Dotlink then independently revalidates the concrete
target-side disclosure before releasing cached content: current issuer trust, current prepared
filesystem mutation capability for canonical native FS requests, current shell ToolPolicy, or
current Job-control ToolPolicy plus exact retained Job availability. Lease expiry and old runtime
generation still block only new effects; they do not erase a factual replay. If either host loses
current disclosure, the caller receives only one generic non-retryable prior-invocation
acknowledgement—no target/ref, Job ID, output size, timestamp, provider/site metadata or protected
payload—and the replay claim remains consumed.

No cross-host preflight protocol, Tool trait hook, replay service or table was added. AW adds only
zero-cost `SourceKind::as_str()` reuse plus its existing source/audience projector. Dotlink reuses
its existing `ValidatedRemoteStart`, prepared `CapabilitySet`, canonical request `access_paths()`,
`SecuredFilesystem::preflight_mutation`, `has_tool_for_policy`, and `JobManager::standalone_status`.
The filesystem replay path performs only authority resolution/preflight: no payload read, lock,
stage or commit. This keeps concrete authority on the machine that actually owns the resource.

Validation on L5: AW production bin check is green; prior policy owner **2/2** and AW Remote Start
owner **5/5** remain green. Dotlink compiles, grouped Remote Start/replay is **16/16**, strict
all-target/all-feature Clippy `-D warnings` is green, and rustfmt/`git diff --check` are green. The
existing routed AW integration binary remains subject to the unresolved L5 SIGKILL during linking;
after the v0.17.7 audit this is treated as an unattributed/infrastructure interruption, not a
proven external-host kill, and the test was not fragmented into replacement fixtures.

### Phase-0B participant Provider/payer checkpoint — complete, uncommitted

Fresh policy admission now reselects the authenticated participant through one shared
`ProviderAccounts::select_exact(actor, identity)` primitive. Full `InvocationIdentity` equality
covers account owner, **payer**, custody/version, executor, model and grant revision; there is no
Session-owner account/payer fallback. Replay lookup still happens first, so a factual consumed
operation never becomes fresh merely because provider authority changed. Guardian/delegate paths
reuse the same exact selection, and the service-less remote router receives the same
`ProviderAccounts` owner directly.

Policy delegation now separates the two principals that were previously conflated: the parent
Session owner owns the delegation root/child Session/journal/lifecycle, while the initiating
participant owns provider/payer/model/tool identity. The participant path is deliberately narrow:
current `Submit` is rechecked transactionally, depth is exactly 1, child routing/constructor replay
are forbidden, and recursive widening remains unchanged/denied. Store model-attempt budgeting
binds the paid identity to the child relation's stored `InvocationIdentity` rather than assuming it
matches the Session owner. Lifecycle mutations authorize the resource owner only. The child Actor
attach path independently rechecks participant `Submit` and the exact ProviderSelection.

Focused evidence without new fixtures: account publication/revoke/regrant **1/1**; Store
participant child creation → running → Bob-identity model-attempt → settlement + revoke denial
**1/1**; policy admission replay **2/2**; `cargo check --offline --locked -j1 -p aw-cli --tests`
green; strict affected all-target Clippy `-D warnings` green; fmt/diff green. The existing
end-to-end policy-router test includes Bob's own payer/provider, revoke/no-fallback and paid
delegate assertions and type-checks, but its root test executable still receives an unattributed
SIGKILL while linking on L5 before assertions. The v0.17.7 parent-thread bug is now a plausible
infrastructure cause, so this is not classified as an outside-host kill and the test was not split
into replacement fixtures.

**Remaining Phase 0B:** compact replay tombstones + removal/qualification of former lifetime audit
ceilings. No commit/push/release.

## LIVE DL-200 implementation checkpoint — Phase 0A, 2026-11-21

Current AW source checkpoint: `c7cc948` (`Checkpoint DL-200 Phase 0 owner hardening`).
It preserves both the pre-R6 Phase-0A Process slice and the independently developed
Phase-0B owner-hardening slice. Phase-0A Process state:

- added shared `Tree::{Empty,Live,Unknown}`;
- `ProcessOutputMeta` carries per-stream completeness; aggregate completeness is derived;
- `ProcessTerminal` now retains `exit + Option<StopRecord> + tree + output`;
- `ProcessReceipt` now stores one ProcessTerminal directly; Outcome/completeness/status/stop
  helpers are derived projections;
- `PipeProcess` owns one private `Scope`; it no longer owns Child + PID + guard separately;
- direct-host fallback is explicitly `aw_platform::DirectScope`: Linux prefers pidfd and falls back safely to the still-unreaped child PID plus process group; Windows owns duplicated leader HANDLE + Job Object; macOS owns child/group identity;
- no public/free readiness API, no higher-layer disarm/release, and the bounded final retry is owned by DirectScope; Darwin EPERM is accepted as NoTarget only when the leader is terminal and remaining scope is proven empty;
- Linux direct observation remains a fallback proof path (same PID namespace + unfiltered
  procfs, zombies excluded, live threads counted), not the target architecture;
- strong Linux target is a tiny AW PID-1 supervisor in a per-command PID namespace with
  Bash/main command as PID 2, instantiated by a real host/Sandbox launcher when promoted;
- Sandbox and Scope are explicitly orthogonal: Sandbox is the durable logical execution
  environment; a fresh private Scope owns one Process lifetime. Unsandboxed/direct remains
  first-class; a Sandbox may enable stronger containment without changing ProcessTerminal;
- sandboxed does not imply PID namespace, Scope backend choice is private/host-owned, and
  launch prefers prepare environment -> prepare Scope -> launch into Scope -> publish;
- `Tree` is immutable pre-cleanup occupancy; cleanup never rewrites it. `Tree::Empty` is
  backend-independent and means the full semantic Process scope is proven empty; direct
  Unix negative group/procfs observation becomes `Unknown` whenever escaped descendants
  cannot be excluded;
- tree facts are not yet projected into compact result strings;
- direct fallback settlement remains non-reaping where needed and settles scope before drain;
- redirected background children are factually `Tree::Live` and are killed before drain;
  inherited-pipe output now quiesces instead of timing out incomplete;
- a launch requirement for closed descendant containment must reject before effects if no
  closed backend is available; never silently downgrade to DirectScope;
- PID-1 supervisor/report loss before the main-command exit fact yields
  `ProcessExit::Unknown`; namespace cleanup never masquerades as the main exit or rewrites
  Tree;
- dotlink Bash/runtime-horizon/result projection is **next and not started**; dotlink must
  consume the same shared Process lifetime owner/settlement semantics, not keep a parallel
  guard/wait/reap runtime and merely copy fields.

Focused green evidence below predates the latest stronger Tree qualification and is **not**
Phase-0 acceptance. Two explicit implementation gates remain: current direct-Unix
`Ok(false) -> Tree::Empty` semantic mapping must become Unknown for weak negative evidence,
and the real dotlink consumer must compile against the shared Process owner without pulling
the full Agent adapter solely for lifetime logic.

Focused evidence:

- affected shared crates compile, including `aw-platform-win`;
- Unix managed-process tests 4/4;
- aw-tools runner tests 4/4 with `full`;
- strict affected all-target Clippy is green;
- DirectScope tests 4/4 and adapter regressions green for redirected-background cleanup, inherited-pipe cleanup, external exit vs connector stop, external signal identity, cancellation, deadline and terminate-once/SIGTERM;
- `git diff --check` clean.

Workspace check note: low-parallel `cargo check --workspace` reached root `aw-cli` and hit
two pre-existing Rust-2024 let-chain expressions in `src/subagents.rs`; those unrelated
files were restored/left untouched and are outside this Phase-0A diff.

Concurrent-work guard: `crates/aw-store/src/job_exposure.rs` became independently dirty
during verification with substantial Job-exposure changes unrelated to Phase 0. It was
not edited/reverted by this work and must be preserved.

## LATEST DL-200 dependency/owner review refinement — 2026-11-21

The external review was accepted with one stronger Process rule:

- Phase 3 now lands the one private replay-safe prepare/publish/reconcile construction
  primitive before `checkpoint.restore`; Phase 4 exposes/reuses it for host/model Agent
  constructors rather than creating another path;
- `Tree::Empty` retains its strong semantic Process-scope meaning. Weak direct-Unix negative
  membership evidence is `Unknown` when escaped descendants cannot be excluded;
- final typed leaf registries are introduced at first semantic use (`EventType` in Phase 2;
  SourceDriver/SandboxDriver/VaultProvider in Phase 3) and Phase 5 composes those same
  owners into ExtensionRegistry without migration/shadow registries;
- dotlink must reuse the same shared Process lifetime owner and is behaviorally qualified,
  not merely field-compatible;
- nested Agents remain allowed within existing bounds, but direct/Agent-mediated/descendant
  nested `batch` stays denied transitively while active Graph-node ownership exists. A later
  independently admitted Turn after release regains ordinary top-level batch eligibility;
- `agent_state_current` is authoritative durable Agent state after one-time **exclusive
  store migration**: complete Agent+ACL seed and new owner/schema epoch activate atomically
  under write exclusion; v1 has no online dual-write/catch-up. SessionStore remains
  Turn/history owner and only Agent lookup/exposure indexes rebuild;
- AW transaction commit is the sole constructor visibility point; post-commit wakes/caches
  are reconstructible accelerators only;
- replay owners compact full detail to minimal never-retry tombstones; replay without current
  disclosure returns only minimal/opaque non-retry acknowledgement and never fresh effects;
- Event cursors/subscriptions/Handlers bind StoreId + **authority-scoped** placement
  generation: hidden Domains cannot perturb observable staleness; authorized cross-store
  scope stales/lags explicitly and progress is revalidated at commit;
- Event projection progress is fenced by one contiguous indexed-through commit position;
  consumers never advance across a missing committed Event projection;
- EventInput acceptance is the one delivery linearization point: subscription generation,
  store affinity, current source/recipient/disclosure authority, dedupe and causal charge are
  checked with input admission; unsubscribe/close/revocation races use transaction-winner
  semantics. V1 Agent delivery requires Event/subscription/causal owner + recipient Input
  owner in one transactional store; cross-store Agent delivery is rejected. Authorization is
  source-first: proven hidden source skips privately without deeper manifest/provider work.
  For an already-visible source, externally mutable disclosure authority must be immutable or
  provider-fenced through acceptance; otherwise `events.read` returns candidate-oblivious
  retryable `authorization_unavailable` with unchanged cursor and subscription/Handler holds
  position with bounded backoff;
- repeated `events.subscribe(..., enabled=true)` on an active same-subject row preserves
  generation/baseline/backlog; lagged re-enable explicitly creates a fresh baseline;
- v36 delivery migration sets `delivery_cutover_rev = current next_event_rev` inside the
  serialized source-owner cutover; entire revisions are owned by one path. Already accepted
  legacy Inputs retain identity and gain immutable compatibility disclosure/provenance
  sidecars; incomplete provenance is conservative `legacy_protected`, while only pending
  pre-cutover deliveries bridge once;
- early leaf registries use the same private staged mutation primitive from first use, so
  Phase 5 composes them atomically without wrappers/migration;
- multi-resource constructors durably claim the existing operation receipt as Prepared
  before the first external/materializing effect; **capture and restore share the same
  prepared SourceDriver operation invariant**, with descriptor pinned to exact driver
  registration + recovery schema. Named sources are bounded (default 128, hard 1024) and
  durable descriptors are non-secret opaque IDs/digests/proofs/handles only. Crash/replay
  inspects/reconciles that candidate instead of blindly repeating effects; live bindings/
  checkpoints/unresolved descriptors block incompatible driver removal/reload, and store-open
  validates persisted dependencies before source effects;
- final publication revalidates all AW-store-owned source/destination/grant/ACL/lifecycle
  authority **inside** the publication transaction and holds AW-owned source fences through
  commit. External evidence must be immutable/non-revocable for the commit interval or a
  provider-enforced fence/lease held valid through the entire AW commit; a pre-commit
  `valid()` check is insufficient. Otherwise the operation stays Prepared/Unknown.
  Revoke/replace-first denies; publish-first remains factual;
- replay guarantees stable effect/created-resource identity rather than indefinite payload;
  ToolCall tombstones follow retained Agent/history lifetime and host-RPC tombstones require
  irreversible request-namespace retirement before deletion;
- `jobs_list` is exposure-store-local and gap-safe. Page one captures publication high-water;
  exact order/cursor key is `(publication_position DESC, canonical_ref ASC)`. A private
  rebuild captures H and, under the final write/swap fence, must verify current head == H or
  catch up `(H,current_head]` before activation; a stale replacement cannot erase newer
  rows. A resumed tree
  frontier is navigation only: every Agent ancestor gate is reauthorized and a now-hidden
  parent discards its entire queued subtree even if a descendant is directly viewable;
- DisclosureManifest is a persistent bounded-fanout content-addressed set/DAG: exact
  provenance facts remain authoritative, while ordinary disclosure checks deduplicate over
  structurally shared stable authority roots with bounded per-request work. An authority
  root is dependency/maximum-ceiling identity only; it identifies the live policy/ACL/group/
  provider owners to recheck and never caches current permission except for an explicitly
  immutable export grant contract;
- the future PID-1 report channel is unidirectional supervisor→host, command descendants
  inherit no writable endpoint, and the host validates framing/launch identity/exactly one
  terminal report so user code cannot forge ProcessTerminal facts;
- Event read privacy promises no direct hidden identity/subject/exact-count/private-position
  disclosure, not constant-time/constant-volume behavior; bounded scans may still permit
  coarse aggregate traffic/timing inference.

## LATEST DL-200 design refinement — 2026-11-20

This section supersedes older DL-200 design summaries below where they conflict.

- one public host constructor: `agent.create(from=Agent|settled Turn)`; no `agent.fork`;
  trusted in-process library code may use typed HistoryBaseRef as a lower primitive;
- model ancestry selector is `agent(..., from=...)`;
- `checkpoint.restore` remains first-class because it restores exact history **plus**
  exact SourceSet into a new Agent + new Sandbox;
- checkpoints capture a plural named typed `SourceSet`; Git is the mandatory first
  SourceDriver and versioned/content-addressed object/bucket manifests fit the same
  fail-closed driver contract;
- Sandbox is canonical at `/d:/i:/p:/s:<sandbox>` as a Project-level sibling of the
  Agent execution branch; it never enters Jobs/control `ExecutionRef` grammar;
- Sandbox is logical mutable execution state. An Agent chooses one Sandbox at creation and
  does not live-rebind in v1; Agents can share one, branch one, or start fresh by creating
  a new Agent; one fresh private Process Scope remains per dispatch;
- named source attachment is only `sandbox.sources.list/set`; SourceRef never carries
  credentials, which remain Vault authority;
- same Sandbox does not imply same authority;
- Agent-scoped VaultGrants project selected provider-backed secrets/services as
  broker/socket/ephemeral-file/env capabilities; Vault authority is never inherited from
  history/Sandbox/checkpoint/ACL state;
- system Event names are bare; custom Events are structurally `#name`; Event routing
  reversibly encodes literal `.` in canonical handles as `%2E`, so resource refs need no
  grammar weakening;
- Events expose stable opaque `Event.id`, durable causal root/hop budgets and internal
  immutable DisclosureManifest refs; read, Agent delivery and durable Handlers all enforce
  exact source + disclosure closure; host also has bounded `events.subscriptions.list`;
- one plain `Extension` registers through one typed `ExtensionRegistry` composition root;
- typed subregistries include Tool/Hook/Action/Resource/View/EventType/EventHandler/
  Provider/ProviderHook/ProcessHook/UI/Setting/State/Compactor plus native SourceDriver/
  SandboxDriver/VaultProvider registries;
- native Rust registration preserves concrete types and may return typed handles; stable
  Extension/local IDs + schema versions own durable/wire identity, never Rust TypeId;
- all contributions from one Extension registration publish atomically across registries,
  but registered/installed definitions are inert until explicitly activated/bound by host
  authority; typed handles stale on their own registration/schema, not unrelated reloads;
- runtime callbacks still use scoped `ctx.tools`, `ctx.state`, `ctx.ui`, `ctx.models`, etc.;
- Context customization is Hook(Context), dynamic Tool visibility/calls use `ctx.tools`,
  Views are pull/read facets, EventHandlers are durable push/background reactions;
- Histate can register fully typed domain Actions/Views/Handlers/UI/Tools/Hooks without
  converting its Rust domain model to arbitrary JSON;
- dynamic Extensions reuse/generalize the existing `aw-extensions` child-process path: one bounded full-duplex stdio protocol projects the same registries and scoped `ctx.*` capabilities;
- Node/Bun/Deno/Python/Rust/etc. participate as ordinary executables; AW owns no npm/pip/cargo marketplace/resolver in v1;
- do not embed a JS runtime or Wasmtime for v1. A WASI Extension may already run through an external `wasmtime run ...` process speaking the same protocol; embedded WASM remains optional later;
- Histate may own a product Session referencing many AW Agents + zero/many Sandboxes and a
  product checkpoint referencing one/more AW Checkpoints; cross-store writes use a
  product-owned idempotent saga/outbox, not AW distributed transactions;
- shared Process settlement is sealed as one small AW delta: `Tree::{Empty,Live,Unknown}`,
  per-stream output completeness and one `ProcessTerminal { exit, stop, tree, output }`
  truth; platform observation stays `io::Result<bool>` and settlement happens before final
  reap/drain;
- dotlink alone owns result/log projection, non-login Bash and the runtime horizon:
  ~30-minute coherent-checkpoint guidance + 35-minute hard conversational command bound;
- one authenticated mutation replay identity/fingerprint protects constructors/additive
  mutations without per-method request-id clutter; multi-resource construction uses private
  prepare -> atomic AW publication -> reconciled cleanup, so half-created resources are
  never public;
- clean and dirty Git checkpoint anchors are both privately retained; submodule contents
  require their own SourceBinding when they must be retained/reproducible;
- Vault `file/env/socket` projections are provider/host-defined safe profiles, never
  arbitrary caller mount/env injection; grant removal never pretends to erase already-
  materialized capability from a running Process;
- the frozen 017 sandbox/mount/config-v13 implementation plan remains frozen.

The canonical detailed authority is the DL-200 SPEC/TODO, not older summaries in this
handoff. The fresh full pre-seal audit and earlier naming/typed-registry/dynamic-host
reviews are clean: no duplicate owner/catalog/database/replay ledger, partial registry
publication, authority/disclosure leak, Event-log duplication, stringly native Histate
path, second transport/runtime stack or Histate/AW ownership conflict remains.

## LIVE published AW + dotlink repin/trust checkpoint — 2026-11-20

This section supersedes older current-state/pending-order text below where it
conflicts.

Current published boundary:

- AW shared source implementation is signed/published at
  `b8a46a942a56a5ae5cb7e2a8fad47010fde4d65b`
  (`Complete v36 runtime admission and process semantics`);
- dotlink consumes that exact AW source commit in all seven direct/transitive AW
  Git packages;
- dotlink signed source checkpoint is
  `648519add3d174b9e13de81aeca62431591dac6d`
  (`Repin AW and complete process-control hardening`);
- dotlink `main` is published through
  `bbd29c13904b7255eb28e2ed6c776c3590ac122a`
  (`Record AW repin and Remote Start trust cutover`);
- the read-only release worktree is currently local
  `release/0.17 = v0.17.6 = 6cd056672d9390b17ac591786253af5f04bfeef1`,
  3 commits ahead of the still-published
  `origin/release/0.17 = v0.17.5 = 3995448d7bf33794ef84c7bb51150d77cc260ada`;
- D4-D7/v0.17.5 semantic equivalence remains closed; the later v0.17.6 forensic delta is
  now captured by sealed DL-200 section 25.11 / implementation Phase 0;
- sandbox/mount/config-v13 remains frozen.

AW v36 completion published in `b8a46a94...` includes:

- explicit v35 -> v36 migration/open coverage and projection backfill;
- exact replay of historical issuer-less v35 Remote Start facts without
  manufacturing v36 issuer evidence;
- `RemoteStartIssuer { client_id, trust_epoch }` and
  `RemoteStartLease { target, issuer }`;
- issuer-bound v2 authorization digest for new Starts, with issuer-less v1 facts
  retained only for exact historical replay;
- issuer/lease-independent recovery of an exact committed Start before new
  mutable authority is consulted;
- indexed canonical Agent lookup with current Session authorization recheck;
- query-only `job_exposure_current` plus bounded keyset pagination for mixed
  Agent/finite Job listing;
- durable Agent/Turn source events, wake admissions and restart recovery;
- shared `ProcessTerminal::status()` projection where physical/semantic process
  outcome and output completeness are orthogonal:
  `Primary` derives from exit/stop evidence and
  `Status.incomplete = !output.complete`.

The dotlink consumer cutover is also complete:

- ordinary child exit immediately performs reasonless managed-descendant
  housekeeping;
- inherited stdout/stderr use a separate 250 ms post-exit drain grace;
- an escaped `setsid` writer cannot erase a known command exit merely by
  retaining an inherited FD;
- the temporary dotlink `shared_process_status` compatibility shim is gone;
  dotlink consumes AW `ProcessTerminal::status()` directly;
- revision-fenced public cancel requires canonical shared Job ownership;
- stdin authority and revision acceptance are linearized before bytes are
  enqueued;
- duplicate static MCP instruction ownership is removed.

Trusted AW Remote Start issuer enforcement is complete target-side:

- ordinary OAuth authentication remains distinct from AW-bridge issuer trust;
- private dotlink OAuth state persists one monotonic trust epoch per approved
  DCR client;
- owner controls are `oauth trust-aw-bridge` and `oauth untrust-aw-bridge`;
- lease issuance is 401 when unauthenticated, 403 for authenticated but
  untrusted clients, and returns issuer-bearing `RemoteStartLease` only for a
  currently trusted bridge client;
- the authorization issuer client ID must match the authenticated OAuth client;
- exact committed replay resolves before current issuer trust;
- revocation blocks a genuinely new Start but does not erase the original
  committed replay;
- re-trust advances the epoch, so an older lease cannot become current again.

Final repinned dotlink qualification on L5:

- main binary: **706 passed / 0 failed / 1 intentional ignored**;
- integrations: **42/42**;
- strict all-target/all-feature Clippy `-D warnings`: green;
- fmt/diff, Alejandra and Markdown (**0 issues / 86 files**): green.

Two combined all-feature test invocations received unattributed SIGKILL before
producing test output or Rust diagnostics. The complete main binary and all six
integration targets were then run serially and are green. At the time these were
treated as infrastructure noise; dotlink v0.17.7 later identified the retireable-
Tokio-worker parent-death bug as a plausible mechanism. They remain non-source
failures, but are no longer attributed to an external host.

Remaining boundaries are external/deferred only:

- native Windows Job Object runtime validation;
- native macOS runtime/deployment validation;
- trusted-selector Bubblewrap runtime smoke on a suitable host;
- frozen sandbox/config-v13 unless explicitly promoted.

No release/tag/deploy action was performed by this source publication.

## LIVE 0.17 fresh-review convergence checkpoint — 2026-11-19

This section supersedes older state summaries below where they conflict.

Current Git boundary:

- authoritative fresh-review AW implementation pin:
  `1a5d0f65208e4a05b737c804a55a3aaad3e2fa59`
  (`Relax shared MCP protocol dependency ranges`), signed and selected as
  `AW_IMPL_SHA`; it follows source checkpoint `7c7de6c9...` and prevents the
  protocol crate from downgrading compatible downstream Tokio/serde_json;
- previous source checkpoint `eb325b31...` is historical and must not be used
  for the dotlink repin;
- AW `HEAD == origin/main == 4234447612421069a746c925c76a25e3ba27774a`
  (`Record final shared 0.17 implementation pin`); final reusable implementation
  remains `AW_IMPL_SHA = 1a5d0f65208e4a05b737c804a55a3aaad3e2fa59`;
- dotlink `HEAD == origin/main == 4c3b96fd5ba9e6772bc159f10a3ad893c9729887`
  (`Record repinned D1-D3 convergence checkpoint`);
- dotlink D0-D3 are published/complete; D4-D7 are the active consumer queue;
- AW and dotlink working trees are clean at this handoff refresh;
- the read-only release reference is now fully published at
  `release/0.17 = origin/release/0.17 = v0.17.5 =`
  `3995448d7bf33794ef84c7bb51150d77cc260ada`. This worktree was not modified
  by this agent.

Fresh-review shared corrections:

- `StopReason::as_str()` is the single shared
  `timeout|cancelled|runtime_error` spelling;
- zero-cost `StopTracker` owns Unknown -> retry reason preservation;
- `ProcessReceipt::stop_record()` exposes the final factual logical stop while
  `ExecutionLifecycleEvent::ProcessStop` remains attempt-level diagnostics;
- v0.17.5 outside-signal projection remains product-only: physical
  `ProcessExit::Signal(n)` plus no reasoned final stop record may become one
  `LOG job exit ... from=outside`; no new AW outside/provenance enum is needed;
- `ProcessTerminal` remains minimal `{exit, stop, output}` terminal truth;
- typed Job/Node receipts now preserve `ProcessTerminal.stop`;
- Job receipt lifecycle distinguishes `revoking`, terminal `revoked`,
  `cancelling`, terminal `cancelled`, and ordinary `settled`;
- physical exit remains
  `ProcessExit::{Code(i32),Signal(i32),Unknown}`, with shared
  `aw_platform::exit_signal(&ExitStatus)` and `signal_name(...)`;
- `JobRef` remains flat/bounded with private fields and typed accessors;
- `RawPageBytes` and `SerializedResultBytes` remain orthogonal;
- bounded diagnostics and typed Job receipt grammar remain shared.

MCP projection is now split cleanly:

- **`aw-mcp-protocol`** owns generic MCP model shaping:
  result validation, 16 KiB result/block metadata bounds, replay-stable receipt
  timestamps, text-only serialized fitting, receipt sidecar reservation,
  heartbeat/progress projection and observer summaries;
- it depends on `aw-tools` with **no aw-tools features**, rmcp model types,
  `serde_json` and Tokio timing/macros — no Agent runtime, reqwest, jsonschema,
  clap or MCP transport stack; receipt decoration takes a feature-neutral
  copyable `ReceiptProfile` and no longer clones whole results just to reserve
  a visible marker;
- the full **`aw-mcp`** client adapter depends on and re-exports that surface;
  it no longer carries a second implementation;
- fitting never silently truncates: the generic marker is mandatory, and
  immutable typed/structured facts fail explicitly when they cannot fit;
- decoration first fits against the full envelope, so a visible stored `ts=`
  that survives fitting never pays an unnecessary sidecar reserve;
- receipt timestamp mutation preserves existing fields under
  `io.abird/receipt` and fails transactionally if the reserved value is not an
  object;
- at the 32-block MCP limit, an existing text block can carry the timestamp
  marker; an all-typed full block set fails explicitly.

Fresh AW validation:

- `aw-tools --all-features --lib`: **357/357**;
- `aw-tools-adapter --all-features --lib`: **255/255**;
- `aw-mcp-protocol`: **12/12**;
- `aw-mcp --all-features --lib`: **20/20**;
- `aw-platform-unix`: **13/13**;
- Unix live PTY integrations: **4/4**;
- cross-UID fixture: **1 intentionally ignored**;
- `aw-terminal --lib`: **20/20**;
- all relevant no-default/minimal checks: green;
- host-side `aw-platform-win` check: green;
- downstream `aw-host` / `aw-cli` and full workspace all-feature check:
  green;
- strict Clippy for core/adapter/protocol/client/platform/terminal: green;
- rustfmt and `git diff --check`: green.

The native Windows Job Object / exit-signal assertions remain authored but
unexecuted on L5 because its Windows Rust std target is unavailable.

Publish and atomic repin are complete. `AW_IMPL_SHA` is fixed at
`1a5d0f65208e4a05b737c804a55a3aaad3e2fa59`. The direct dotlink AW set now
pinned atomically is:

- `aw-tools`;
- `aw-tools-fs-unix`;
- `aw-tools-fs-win`;
- `aw-platform`;
- **`aw-mcp-protocol`** (not the full `aw-mcp` client adapter).

All direct/transitive AW Git packages in dotlink resolve to that exact SHA,
with no registry package/version churn and no path override. Frozen
sandbox/config-v13 work remains untouched and deferred.

## Latest AW-tools published checkpoint — 2026-11-18

- Shared-runtime implementation commit:
  `be6d48db552fd44b9dd85364cd8734454109ce68`
  — `Harden shared Job output and journal uncertainty`; strict-ACK follow-up
  `26a8c788d6dc7e0a7fe16995f8057fb332440978` remains the D1 ACK-compaction
  checkpoint. Writer-quiescence landed in
  `beef1bc2d2f37b5660ebe928d368bca37368e608`; the current shared metadata pin
  is signed/published `7e6fe20a95640e32610819ce94b61a121e165dea`
  — `Align shared Job list metadata`.
- Local `main` contains signed typed-media implementation
  `d6009deaea31abe0cdfbd87b4de48b0eaf9a0ba0` plus its owning-plan follow-up;
  `origin/main` remains published `7e6fe20a95640e32610819ce94b61a121e165dea`
  until a separately authorized push.
  Dotlink `main` is published at
  `5381729cd469eda54691e540deb3fee13e9f3e3e`
  (`Complete shared Toolset metadata adoption`) and consumes `7e6fe20` in all
  three shared dependencies/lock records.
- Git reports **Good ED25519 signatures** for the published AW commits using key
  fingerprint `SHA256:4aB+NvRb1shCx4xjtZDr2Y7FzfHGph80eFtpF+pHuCI`; L5 has
  no `allowed_signers` principal file, so local trust status is `U` rather than
  a principal-mapped `G`.
- Current implementation qualification: `aw-tools` **341/341**,
  `aw-tools-adapter` **251/251**, read-only shared **110/110**, strict
  all-target/all-feature Clippy, formatting/diff checks, minimal shared build,
  MCP, minimal CLI and full CLI all green.

## Typed MCP wire/media checkpoint — 2026-11-18

- Signed local AW checkpoint `d6009de` adds bounded `aw_mcp::McpToolResult` as
  the raw typed MCP result boundary. It preserves current RMCP Text/Image/Audio/
  Resource/ResourceLink blocks plus structured content, with 32-block and
  existing 128 KiB semantic-result bounds plus bounded metadata overhead.
- Existing `ToolOutput` and the Agent/provider conversation path stay text-only.
  The ordinary MCP `RemoteTool` path still rejects non-text content; this work
  does not implicitly grant provider media delivery, device/media consent or a
  new durable media transcript format.
- Real cross-repo qualification uses exact published dotlink `5381729` over
  stdio with a private temporary profile: `bread(format=mcp)` preserves a PNG
  image block (`image/png`), WAV audio block (`audio/wav`) and PDF embedded
  resource (`application/pdf`) through AW's MCP client. Synthetic regressions
  also prove non-text text-path denial and block/payload bounds.
- Current gates: `aw-mcp` **18/18**, strict all-target Clippy `-D warnings`,
  downstream `cargo check -p aw-cli --lib`, rustfmt and diff checks green.
- Remaining media work is explicitly **provider/model delivery**, durable media
  receipt/history semantics and consent—not MCP wire interoperability.

## Current dotlink D1–D4 security checkpoint — 2026-11-17

- Signed implementation commit `26a8c788d6dc7e0a7fe16995f8057fb332440978`
  — `Preserve strict output ACK replay across compaction` — contains the shared
  fix discovered by dotlink D1.
- Dotlink's first D1 delegation removed its duplicate shared delivery watermark
  and exposed one shared bug: strict `acknowledge_delivered_output` rejected a
  lost-response replay of an already-ACKed owner watermark after another owner
  legitimately compacted the physical retained prefix below it.
- The fix validates exact owner + delivery history first, accepts only an
  already-committed `through <= owner.through` replay, and still requires current
  retained bytes for every **new** ACK advance. Foreign owners and new ACKs into
  compacted-away bytes remain rejected.
- The owner-aware compaction regression exercises the strict API for both the
  replaying Job owner and independent Task owner. Full shared **339/339** and
  minimal Job-runtime **200/200** tests pass; strict all-target/all-feature
  `aw-tools` Clippy, format and diff checks pass.
- `beef1bc` is published and the current uncommitted dotlink D1–D4 worktree
  pins all three AW dependencies/lock records to it. D1 remains complete there: shared
  delivery proof + Through-ACK + omitted-offset Finish + aggregate
  `jobs_get.tail` all delegate to AW. Tail uses the shared 512-default / 1024-max
  combined stdout+stderr split/redistribution and remains a pure peek with no
  delivery/ACK credit.
- D2 is also complete without a production grep fork. Dotlink direct MCP and
  Graph-native grep already use AW's exact schema, `request::parse`,
  `direct::execute`, and `search::grep`. A real stdio regression qualifies exact
  files/directories, runtime context 0/8/128, rejection of 129 and unknown
  fields, asymmetric side overrides, pagination/resume, compact incomplete
  projection, and native `batch` parity.
- Dotlink's first D3 owner-policy review found one concrete host/shared mismatch:
  standalone shell Jobs could become native MCP Tasks while the immutable shared
  plan said `task_result_eligible=false`; dotlink then attached a private
  hash-derived Task owner outside AW's plan policy. The current dotlink tree now
  declares standalone Process Task-result eligibility in the sealed plan and
  derives the exact lease with shared `task_result_owner(id, 1)`. Native and
  shell Graph plans remain Task-ineligible; non-Task dispositions release the
  prospective lease only after terminal metadata fixes the retained prefix.
- Hosted physical-delivery semantics still require positive POST delivery plus
  replay commit; 404/expiry/ambiguous delivery does not ACK the inner request
  key. A second D3 review found a real old-owner leak on namespace/execution-
  authority rotation: outer replay state could become retired/uncertain while a
  hidden durable shell request key still pinned the inner Job/spool. Dotlink now
  records bounded shell-owner dependencies before dispatch and routes revoked
  generations through its existing `RetireShell → retire_job_request_delivery`
  queue. A real replacement-client regression proves the same execution is
  exposed/released without rerun, while ordinary mutations remain `Uncertain`.
- Optional `consumer_output_owner` leases remain intentionally unadopted because
  dotlink currently has no distinct authenticated output-consumer audience beyond
  canonical Job/model and native Task owners.
- Final D3 audit adds direct proof that Busy old-owner retirement stays queued
  until the active response attempt releases, then retires/exposes the same Job;
  positive `Delivered` tombstones remain final under later authority revocation
  even with a registered shell-owner dependency. Runtime replacement sequencing
  was re-read end-to-end: old transports are cancelled/drained before a new
  runtime/client is constructed, and cleanup failure blocks restart.
- D4 independent review found one additional dotlink-host bug outside AW shared
  semantics: a cached shell response whose live sandbox guard was revoked could
  become generic uncertainty while hidden discard was Busy, allowing later
  expiry to lose cleanup while the revoked request key remained. Dotlink now
  carries guard revocation through the same bounded shell cleanup queue in an
  explicit **discard** mode; Busy cleanup stays queued, revoked hidden work is
  cancelled/discarded rather than exposed, and ordinary old-owner retirement
  still exposes the same execution. A red regression fails before and passes
  after the fix; no AW source change was required.
- D4 all-feature host qualification is **684 passed / 1 ignored** in the binary
  plus **36/36 integrations**; strict all-feature Clippy/fmt/diff/Alejandra pass.
  Repo-wide dotlink Markdown is **0 issues across 76 files**. All Nix check
  derivations are green using command-local verified SSH + an immutable Nix-store
  CA bundle. The hermetic Nix test fixture now supplies pinned Bash explicitly and
  passes **684/0/1 + 36/36 integrations** with a verified store output. Native full
  Bubblewrap qualification is also **684/0/1 + 36/36**, and all seven targeted
  GPU/KVM/device-security cases pass on a capable host. D1–D4 are complete.
  Fresh post-repin Rust qualification on `beef1bc` is **684/0/1 + 36/36**,
  strict all-feature Clippy/fmt/diff green.

## Repository state before this review

- Branch: `main`
- HEAD / `origin/main`:
  `7d09d5f3c882894cd46b427a89fa75280223115a`
  — `Advance workspace views, remote resources and handoff`
- Previous AW-tools merge:
  `0d2b4e3`
  — `Build configurable toolset and harden shared Job control`
- The worktree was clean, nothing staged, with one worktree.
- `.agents/plans/ux/**` had no worktree or staged diff.
- Use `dotlink---l5` only. Do not use A1.
- Do not create another worktree.
- Do not commit/push/tag/release/deploy without explicit authorization.
- Keep implementation turns near 30 minutes and checkpoint coherently.

## AW tools merge review — 2026-11-16

The merged boundary remains sound:

- `aw-tools` owns canonical transport-neutral filesystem, Graph, finite-Job,
  Toolset metadata/limits and typed receipt semantics.
- `aw-tools-adapter` remains AW projection/compatibility glue. It does not own a
  second filesystem engine, JobManager, scheduler or authority source.
- `Toolset::only` constrains both direct filesystem registration and Graph
  native leaves.
- Tool metadata overrides are presentation-only: the thin described-tool wrapper
  delegates availability, validation, parallelism and execution to the original
  Tool and cannot change name/effect/schema shape/grants.
- AW `ToolMode`, selected tool names, ToolPolicy, execution site and live Actor
  Envelope remain independent positive authority gates.
- finite `jobs_get` output disclosure independently rechecks live
  `jobs_read` authority before retained bytes are appended.
- finite `jobs_ack` composes current `ToolBindingAuthority` and live
  `AgentStepGate` commit guards around exactly one synchronous JobManager
  ACK/Finish mutation. The established lock order remains
  ToolBindingAuthority → Actor runtime → JobManager.
- shared delivered-output proof credits only raw bytes actually represented by a
  successfully validated finite projection.
- Graph `unknown` remains dominant over mixed known outcomes; explicit Finish
  refuses unresolved effects.
- canonical grep parser/schema/engine remain shared by direct and Graph
  execution.

### Review fixes currently uncommitted

Only narrow merge-quality corrections were required:

- update four hex/digest parsing loops to the Rust 1.98 strict-Clippy-preferred
  `slice::as_chunks::<2>()`; behavior is unchanged and the repository MSRV
  remains Rust 1.88, where this API is available;
- replace stale hard-coded `jobs_get tail 0..1024` / `wait_ms 30 seconds`
  validation messages with truthful configured-ceiling messages. Enforcement
  already used the configured `JobProfile`; only the diagnostics were stale;
- reconcile the toolset-builder and Job-output/grep TODOs with the actual merged
  commit `0d2b4e3`;
- clarify in the dotlink-tool-port plan that its November 9 AW revisions are
  historical consumer pins, not evidence that dotlink already consumes the
  newer Toolset/Job-control merge.

### Still open — do not claim complete

The approved Job-output contract still has two intentionally unfinished
observation semantics:

1. finite `jobs_get.wait_ms` must become lost-wakeup-safe and event-driven,
   waiting **only for settlement or deadline**. Current code still polls at
   10 ms and can return on any revision change.
2. finite `jobs_read.wait_ms > 0` must wait for new bytes or EOF/settlement at
   a nonnegative absolute stream offset. Current finite-Job path still rejects a
   nonzero wait; negative offsets remain nonblocking snapshots.

These belong to
`.agents/plans/ai-native-tool-output-grep-2026-11-15/` and are the next shared
Job semantics work. Do not hide them by marking the whole plan complete.

Before dotlink adopts configurable grep work profiles above AW defaults, B6
should also decide/document explicit product-neutral shared grep safety maxima
rather than inventing host-independent caps ad hoc. AW itself already prevents
widening beyond its configured/default product ceilings.

## Current uncommitted review paths

Preserve exactly these review changes unless the user asks otherwise:

- `.agents/docs/CURRENT_HANDOFF.md`
- `.agents/plans/ai-native-toolset-builder-2026-11-15/TODO.md`
- `.agents/plans/ai-native-tool-output-grep-2026-11-15/TODO.md`
- `.agents/plans/dotlink-tool-port/TODO.md`
- `crates/aw-tools/src/filesystem/direct.rs`
- `crates/aw-tools/src/filesystem/request.rs`
- `crates/aw-tools-adapter/src/binary.rs`
- `crates/aw-tools-adapter/src/jobs_tools.rs`

Nothing should be staged or committed without explicit authorization.

## Validation at this checkpoint

Fresh review gate after the code fixes:

- `aw-tools --all-features --lib`: **327/327**;
- `aw-tools-adapter --all-features --lib`: **242/242**;
- `aw-agent-core --lib`: **90 passed, 1 ignored**;
- read-only Toolset tests: **9/9**;
- `aw-tools --no-default-features`: green;
- strict affected-crate all-target/all-feature Clippy with `-D warnings`: green;
- formatting: green.
- downstream `aw-mcp`, `aw-host`, and `aw-cli --lib` checks: green.
- `git verify-commit 0d2b4e3` reported a good ED25519 signature, but L5 lacks
  the configured `allowed_signers` file, so principal trust resolution is
  environment-incomplete rather than fully verified here.

Run the final stable-tree diff/staging/UX audit before handing off.

## Other active work

Workspace/remote-view state moved in `7d09d5f`; use the live
`.agents/plans/workspace-views/TODO.md`,
`REMOTE-DEVICE-TRUST.md`, and `NEXT-AGENT.md` for that continuation. Do not
infer its current gate from the older November 15 snapshot prose.

Release-readiness and platform-native external gates remain separate from this
AW-tools review.

## 2026-11-17 AW–dotlink tools handoff update

The newer, comprehensive **shared-toolset/Job-output** handoff is [AW-DOTLINK-TOOLS-FULL-COMPREHENSIVE-HANDOFF-2026-11-17.md](AW-DOTLINK-TOOLS-FULL-COMPREHENSIVE-HANDOFF-2026-11-17.md). It supersedes this dated file for the post-merge Job wait, owner/ACK, journal and dotlink migration state. Keep this file for its original AW merge review and broader Workspace context; live code/tests and the active owning plan take precedence.

## 2026-11-18 current AW-tools revalidation

- Revalidated current `HEAD == origin/main == beef1bc` and reviewed the
  post-`0d2b4e3` shared changes through `be6d48d` and `26a8c78`, plus the
  current dotlink D1–D4 consumer paths. The older 2026-11-16 “Still open” wait
  bullets above are historical: settle-only `jobs_get` and byte/EOF-aware
  finite `jobs_read` are implemented and qualified in the active Job-output
  plan.
- Two adjacent shared removal defects were found red/green: a locally terminal
  Job with a still-live retained `OutputWriter` could be erased by
  `discard_unexposed_terminal`, and automatic exposed-capacity pruning could
  erase the same state when that live stream retained zero bytes. The published
  `beef1bc` fix applies the same writer-quiescence invariant already used by
  `expire_terminal` to both paths; after `OutputWriter::finish`, ordinary
  hidden retirement/capacity reclamation proceeds.
- `has_nonterminal_jobs()` now treats unfinished retained writers as live
  runtime work because AW uses it to fence parallel-policy changes and Session
  scope replacement. Execution terminality remains a separate factual state;
  this does not alter `Snapshot::is_known_terminal()`.
- Source change is signed/published in
  `beef1bc2d2f37b5660ebe928d368bca37368e608`
  (`Harden Job writer quiescence`). Preserve the existing dirty documentation
  changes in this file and the Job-output TODO; nothing else is staged.
- Final post-fix gate: `aw-tools` **341/341**, adapter **251/251**, Agent core
  **90 passed / 1 ignored**, read-only shared **110/110**, minimal shared build,
  strict affected-crate Clippy, `aw-mcp`, `aw-host`, `aw-cli --lib`, and
  rustfmt all green.
- Dotlink repin qualification on the exact Git dependency is also green:
  all-feature binary **684 passed / 1 ignored**, integrations **36/36**,
  locked all-target/all-feature check, strict Clippy, fmt and diff checks.

## 2026-11-18 B6 Toolset cross-product checkpoint

- Published dotlink `main` is now
  `4f343c3183d427e036a6cb1a9cc42c8a4f2c2cb4`
  (`Complete AW shared-tools convergence`). The current uncommitted B6 slice
  is repinned to published AW
  `7e6fe20a95640e32610819ce94b61a121e165dea`.
- The current dotlink B6 slice consumes one shared immutable `Toolset` for
  canonical filesystem, shell, batch and finite Job MCP descriptors.
  Runtime Job defaults now come from one `DOTLINK_JOB_PROFILE` matching the
  shared contract: tail 512/1024, waits 30 s, list max 256. Toolset does not
  replace dotlink policy/sandbox/replay/transport authority.
- Dotlink deliberately leaves `ReceiptProfile` disabled: no `ts` or
  checkpoint metadata is added until a typed shared receipt can carry factual
  status. Existing free-form MCP strings are not reparsed for presentation.
- B6 review found one shared descriptor gap: `JobsList.limit` had the
  configured maximum but not the runtime-universal `minimum=1`. Published
  AW `7e6fe20` now projects that lower bound while preserving stricter host
  minima; focused Toolset **12/12** and full
  `aw-tools` **341/341** plus strict Clippy/fmt/diff are green.
- Dotlink is repinned to `7e6fe20`; the local lower-bound shim is removed.
  Shell/PowerShell/Batch and finite Job provider metadata use one shared
  descriptor projection after host dynamic limits. Inspection, `list_tools`
  and `get_tool` report the same shared canonical titles while product
  descriptions/schema shapes remain unchanged.
- Current dotlink validation is **685 passed / 1 ignored + 36/36 integrations**,
  all-target/all-feature check, strict Clippy, fmt and diff green.
- B6 is complete for the current product surfaces. Release/version/tag/deploy
  remains separate.
