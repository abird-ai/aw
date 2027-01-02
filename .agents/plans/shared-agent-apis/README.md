# Shared Agent APIs

Author: @pvl
Co-authors: GPT-6.3 Astra
Owner: @pvl

[Rust API and peer review](AUTHORING.md) · [Start with the experience](#one-conversation-from-the-callers-point-of-view) · [Work and checks](TODO.md) · [Ordered model I/O](../provider-contracts-2026-12-20/MULTIMODAL.md)

## Scope

Share the work behind AW's native callers, restricted senders and contained
repository tools. Keep one Agent, TurnMachine, ToolRegistry, ToolPolicy and
authoritative TurnJournal. Applications choose policy and own their effects.
Use [aw-tools](../../../crates/aw-tools/README.md) as the model: small direct
operations, typed facts, borrowed data and thin adapters.

## One conversation, from the caller's point of view

**AW should be multimodal by design, not a text Agent with voice and
video bolted on.** The same person should be able to speak, show, point,
type, interrupt and return tomorrow without changing Agents. The same
application should be able to offer that experience without changing
databases.

This is the proposed Rust design. For current APIs see the [SDK](../../docs/SDK.md)
and [composition profiles](COMPOSITION.md#current-implementation).
Start with the user experience; follow
the links for the exact API examples, limits and failure behavior.
[Shipped consumer APIs](#consumer-apis) and [open work](TODO.md#current-work)
are separate.

| Design | Responsibility | Start here |
| --- | --- | --- |
| [Sessions](SESSIONS.md) | Execution, Turns, children and checkpoints | [Prompt, attach, run or resume](SESSIONS.md#start-with-the-caller) |
| [Inputs](INPUTS.md) | Editable multimodal intent and durable queues | [Stage, enqueue, edit, reorder or pull](INPUTS.md#an-editable-collection) |
| [Realtime](REALTIME.md) | Live multimodal conversations, capture, dictation and streaming | [Six experiences, one API](REALTIME.md#the-experiences-to-design-for) |
| [Hooks](HOOKS.md) | Execution lifecycle, interception and observation | [Select gates and observers together](HOOKS.md#protect-writes-and-observe-results) |
| [Composition](COMPOSITION.md) | Recursive Agent Tools, execution environments and MCP | [Call a researcher and reviewer](COMPOSITION.md#bring-everything-together) |
| [Storage](STORAGE.md) | SQLite, PostgreSQL, JSONL and application-owned persistence | [Choose who owns each fact](STORAGE.md#start-with-the-caller) |

[Follow one review through the library](AUTHORING.md#follow-one-review-through-the-library),
from the simplest prompt to a typed specialist and nested human review,
or read the [comparison with Pi, Goose, Rig and OpenAI](AUTHORING.md#what-the-other-libraries-teach-us).
These decisions apply across the six designs. They do not describe a
separate SDK, runtime or product.

### Ask, show, interrupt, return

*“Why does this jump when I click here?”* The person asking is looking
at a moving window. The answer depends on **which frame was on screen
when they pointed**, not the screenshot available when the network
request finishes.

**1. Bind once.** A standalone caller can still use `agent.prompt(...)`.
A managed application opens the original branch and selects its
[review and disclosure rules](HOOKS.md#protect-writes-and-observe-results).
The following is one connected example; `hooks` is the set shown there.

```rust
let branch = store.sessions(&access)
    .open(&session_id, &branch_id).await?;

let controller = controller.with_hooks(hooks)?;
let mut session = controller.attach(agent, branch.journal(), verify_input)?;

let inputs = session.inputs();
let updates = session.watch().open().await?;
```

The application can supply its own journal in place of `branch.journal()`.
Give the editor `inputs` and the viewer `updates` before the conversation
borrows the Session. Neither handle owns the drive. A viewer joining later
needs current disclosure rights, not a microphone or a new model call.

**2. Show the problem.** Open the [conversation](REALTIME.md#ask-about-what-you-see)
on that Session. The microphone, window and pointer are three tracks
in one [take](REALTIME.md#what-does-this-mean). Sending the screen to
a remote model requires a decision *before the first frame leaves*.
“Show me where” permits no click or change to the application. A
[guidance overlay](REALTIME.md#show-guide-or-act) requires its own
explicit Write grant, separate from both observation and control.
Authorizing the eventual prompt cannot retroactively authorize an upload.
An incompatible route must explain what it cannot preserve, not quietly
replace the demonstration with a caption.

**3. Answer naturally.** The model can speak and show a diagram. If a
whole-answer check is required, both wait for release. If the user talks
over the answer, [silence playback immediately](REALTIME.md#when-the-user-talks-over-an-answer).
What was generated, what was released and what was actually presented
are different facts. A late frame must not bring the old answer back.

**4. Decide what happens next.** “Actually, compare it with this clip”
can be a [new live take with a reference](REALTIME.md#add-typed-text-to-a-live-take).
“Fix it, but leave the tests alone” can be an explicitly targeted
[steer](INPUTS.md#steering-and-follow-ups) if that Turn is still running.
A proposed write follows ordinary approval and Tool policy. An interrupted
speaker does not prove an interrupted write. If the outcome is unknown,
inspect the original operation before acting again.

For the [multi-Agent version](COMPOSITION.md#bring-everything-together),
the parent can delegate research to a private worker and review to a
specialist in the parent's environment. Pass the exact change under review,
not the entire screen or an implicit right to modify the workspace.
[Check nested approvals](HOOKS.md#review-pending-actions) at the original
owner, not through a general “trust this reviewer” switch.

**5. Keep the work, not the devices.** To leave a note for tomorrow,
[dictate a draft](REALTIME.md#dictate-a-draft). To keep the demonstration,
[save a recording explicitly](REALTIME.md#save-a-demonstration-instead-of-sending-it).
These are alternatives, not automatic copies of what just happened.
A user who chose not to record cannot recover expired frames later.
Here the user edits a saved note and attaches a clip already in custody:

```rust
// The editor holds a saved draft, not a live recording handle.
let mut edit = inputs.edit(&draft).await?;
edit.attach(reference_clip);
let saved = edit.save(edit_key).await?;

// Only on Send, after the user has reviewed that exact revision:
let pending = inputs.enqueue_draft(&saved, send_key).await?;
```

While the conversation owns the drive, the editor can save, reorder or
submit work without driving the Agent. Once the call releases its borrow,
the same Session can use
[ordinary `run_next`](INPUTS.md#start-with-the-caller). There is no
second loop polling the queue in parallel. To find this particular
answer, [follow the returned submission](INPUTS.md#wait-for-my-submission),
not the next Turn that happens to finish.

### What survives a disconnect?

| The user says… | Recover | Never infer |
| --- | --- | --- |
| “Show me where we were.” | [Authorized snapshot and committed changes](REALTIME.md#join-follow-and-reconnect) | Permission to capture or run |
| “I want to finish editing.” | [Saved revision and attachments](INPUTS.md#after-a-crash) | That a partial transcript was saved |
| “Did you send it?” | [Original take receipt](REALTIME.md#add-typed-text-to-a-live-take) or [queue receipt](INPUTS.md#a-lost-reply-must-not-pop-twice) | That a lost reply means nothing happened |
| “Did that write finish?” | [Original Tool and settlement evidence](HOOKS.md#recovery-and-replay) | That an observer failure undid the effect |
| “Continue the interrupted Turn.” | [An eligible, explicitly claimed checkpoint](SESSIONS.md#checkpoint-completed-work-not-a-future-send) | That reconnecting a call resumes a Turn |

The initial checkpoint path **does not** resume this live, hook-bearing
example. Reopening a saved draft, resuming a viewer and continuing a
verified Read group solve different problems.

### What composes across the six designs

- **[Dynamic Tool discovery](COMPOSITION.md#discover-before-disclosing)** — large specialist and MCP catalogs without sending every schema to every model request.
- **[Retrieval and context composition](COMPOSITION.md#discover-before-disclosing)** — application-selected indexes and evidence without mandatory vector database dependencies.
- **[Explicit Agent handoffs](COMPOSITION.md#who-answers-next)** — distinguish asking another Agent from transferring conversational responsibility.
- **[Transaction-local Input submission](STORAGE.md#submit-and-fork-under-the-right-owner)** — commit application workflow changes and AW submissions together.
- **[Explicit branching](STORAGE.md#submit-and-fork-under-the-right-owner)** — explore alternative approaches without duplicating execution obligations.
- **[Nested progress observation](COMPOSITION.md#typed-specialist-boundaries)** — follow children without starting additional execution loops.
- **[Actionable failure semantics](AUTHORING.md#make-failure-actionable)** — distinguish rejection, conflict, proven non-dispatch, uncertain execution and failed result delivery.
- **[Optional observability](AUTHORING.md#stream-without-a-second-run)** — derive tracing and timing from existing execution identities without imposing a telemetry backend.

### Implementation order

- Compile [the proposed caller examples](AUTHORING.md) against public
  exports first. Reconcile the direct and managed result, typed Tool and
  projection contracts before migrating implementations. No SDK caller
  should have to import the CLI.
- Settle the [Session and journal boundary](SESSIONS.md#migration-boundary)
  together with [storage ownership](STORAGE.md#rollout) and
  [Input delivery](INPUTS.md#migration-boundary). Port existing Rust
  callers together. Do not wait for a PostgreSQL rollout to make the
  execution model coherent.
- Use [existing hook owners](HOOKS.md#build-on-what-ships) and one
  [audio **and video** path](REALTIME.md#delivery-order) from the first
  live integration. Exercise a silent demonstration and speech with a
  shared window through the same driver. Avoid an audio-only core that
  has to be redesigned for video.
- Exercise [specialist composition](COMPOSITION.md#implementation-order)
  against the same driver. Start with one named call, then reuse it for
  multiple specialists, constrained recursion and catalog selection.
- Qualify actual backends, live transports, providers and devices where
  their guarantees are needed. Use [the same demonstration](TODO.md#realtime-checks)
  to check the boundaries together. No source break authorizes a storage
  migration, new device permission or downstream rollout.

The desired outcome is **more capability with fewer concepts, fewer
methods and less integration code**. A text-only caller still needs none
of the media, hook or storage machinery.

## Managed Sessions

[Session, Turn and checkpoint design](SESSIONS.md) · [Migration and checks](TODO.md#managed-sessions)

Bind once with `controller.attach`; use `session.turn(&selection)` for
`run_next` or an explicit, eligible `resume`. Children use the same
execution path. One journal owns the evidence. Checkpoint and erasure
enrollment remain separate from the ordinary managed driver.

## Durable Inputs

[Input design and API examples](INPUTS.md) · [Work](TODO.md#durable-inputs) · [Checks](TODO.md#durable-input-checks)

An Input is editable intent. A Turn is an admitted execution. The journal
records immutable evidence. Keep a scoped `session.inputs()` handle usable
while the Agent is running. Stage, enqueue, reorder, change content and
attachments, or [pull into a saved draft](INPUTS.md#pull-is-a-durable-transfer)
without losing the last copy. A claim ends editing. Follow-ups start new
Turns; steering and interrupts target one exact live Turn.

The [private SQLite client](../../docs/SDK.md#edit-and-follow-a-native-submission)
supports text, anchored draft edits, keyed transfers and exact waits.
Build on the [existing owners](INPUTS.md#what-already-exists), not on a
second mailbox. The target includes durable multimodal composition; current
private prompt media support does not imply queued or same-Turn support.

## Live multimodal

[Conversation API](REALTIME.md) · [Work](TODO.md#live-multimodal) · [Checks](TODO.md#realtime-checks)

The [finite SDK profile](../../docs/SDK.md#submit-a-timed-demonstration)
uses explicitly supplied clips and one in-memory Session claim. A host
can bind an indexed window to a highlight viewer and release final text
for speech. Devices, rendering and synthesis stay with the application.
The broader experience below is the design target.

Show a camera, share a window, point, speak or type in one conversation.
`session.conversation(&selection)` binds typed inputs and outputs; a
[take](REALTIME.md#what-does-this-mean) groups simultaneous tracks into one
Input. Ordered parts still describe discrete content. One controller
drives ordinary Turns. Neither a frame nor a connection starts a Turn.

- [Dictate into a draft](REALTIME.md#dictation-is-composition), keep a
  clip, or submit an authorized live take. Do not record implicitly.
- [Watch](REALTIME.md#watch-without-driving) committed facts and optional
  previews without opening a device or taking execution custody.
- Negotiate [the actual combination](REALTIME.md#negotiate-the-whole-operation).
  No silent conversion to text, screenshot substitution or second model.

## Execution hooks

[Authoring API and examples](HOOKS.md) · [Work](TODO.md#execution-hooks) · [Checks](TODO.md#hook-checks)

`before` selects a typed gate for a pending decision. `on` observes a
released fact. Keep [Next and Defer](HOOKS.md#one-flow-two-verbs), exact
registration and existing Event owners. Cover [main lifecycle points](HOOKS.md#lifecycle-catalog)
without giving a hook new authority. Reviewing a normal finish must never
delay Stop, mute, revocation or required settlement.

## Agent composition

[Caller API and examples](COMPOSITION.md) · [Work](TODO.md#agent-composition) · [Checks](TODO.md#composition-checks)

Use the same configured Agent directly, as a model-callable Tool, or
through an explicitly selected MCP projection. Compose focused specialists
recursively without another execution loop.

- `reviewer.as_tool(...)` offers a [fresh focused execution](COMPOSITION.md#fresh-focused-execution).
  For a [persistent collaborator](COMPOSITION.md#continuing-an-existing-specialist),
  the [Host SDK](../../docs/SDK.md#continue-a-private-child) offers a keyed submission.
  Never copy a running Agent to implement the first, or start a second
  driver to implement the second.
- [Named Tools and a catalog](COMPOSITION.md#named-tools-and-the-agent-constructor)
  present the same authorized delegation path. The model chooses a task
  and an eligible capability, not the child's credentials or resource limits.
- [Placement belongs to the binding](COMPOSITION.md#execution-environments-are-an-independent-choice).
  A reviewer can run with the parent while a researcher uses a private
  worker. A [nested checker](../../docs/SDK.md#choose-a-worker) can share
  that researcher's group. **Shared execution is not shared authority.** Workspace access,
  funding, physical limits and Session history remain distinct.
- [MCP Tools, prompts, resources and skills](COMPOSITION.md#mcp-servers-prompts-skills-and-resources)
  retain source and trust boundaries. Discovery does not grant access or
  turn retrieved content into system instructions.

## Composable storage

[Store design and API examples](STORAGE.md) · [Work](TODO.md#composable-storage) · [Checks](TODO.md#storage-checks)

Make SQLite, PostgreSQL and JSONL first-class choices in the standard AW
distribution. SQLite remains the local default. The [SDK](../../docs/SDK.md#choose-a-session-store)
now separates local SQLite and JSONL from an optional PostgreSQL adapter
for provisioned application projections. Full Host service parity and
distribution defaults remain separate qualification decisions.

- [Use AW's Store](STORAGE.md#start-with-the-caller) for a standalone
  application. Select a backend without teaching the Agent about databases.
- [Embed AW operations](STORAGE.md#application-owned-transactions) in an
  application's native transaction. One commit covers the AW intent and
  local business decision. AW never commits behind the application's back.
- [Bring your own Store](STORAGE.md#abird-platform) when the application
  already owns those facts. Reuse AW's validation and transitions without
  adopting an AW schema or recording the same operation twice.

These designs meet at [one journal owner per execution](SESSIONS.md#one-journal-owner).
Link parent and child evidence without duplicating either history.
Execution and checkpoint recovery change together. Storage extraction,
production qualification and downstream adoption have separate decisions.
The remaining sections describe the existing SDK work, not the new signatures.

## Consumer APIs

[Embedding AW](CONSUMERS.md) covers exact pre-effect checks, finite Jobs
and delivery, request-aware journals, command capture and authorized text
and mutation helpers. See the [SDK entry points](../../docs/SDK.md#preflight-exact-results-and-requests).
Consumer migrations and [production lifecycle holds](CONTINUITY.md) are separate.

## Execution placement

[Runtime scope and target design](EXECUTION.md) · [Resource domains](RESOURCES.md) · [Rollout](TODO.md#execution-placement)

The CLI server commands default to one private process per active Session.
Ordinary CLI, SDK and RPC calls remain direct. Use `--session-execution`
to override server placement explicitly.
See [current support](EXECUTION.md#current-support) before selecting a Toolset.
Unsupported bindings fail closed; a process by itself is not a sandbox.
Signal cancellation and let the driver settle. On loss, inspect the original
Run before explicit reactivation. See [worker lifetimes](../../docs/SDK.md#hosted-session-workers).

## One breaking Rust change

This table describes the **earlier** coordinated migration. The next
[caller API](AUTHORING.md#one-way-to-ask-one-kind-of-result) changes Rust
construction and call signatures, not the underlying validation contracts.

The [SDK migration guide](../../docs/SDK.md#port-a-rust-host) covers the
coordinated source change. Keep the ordinary text call. Replace implementor
contracts that allowed contradictory states, without a parallel `V2` family.

| Boundary | Replace | Keep |
| --- | --- | --- |
| [Agent](#agent-entry) | `prompt_as` and `*_with_options` combinations | `prompt`, `generate`, trusted `generate_from` |
| [Provider](../provider-contracts-2026-12-20/MULTIMODAL.md#one-provider-invocation) | Five execution methods, repeated validation, string finish plus independent calls | One checked request, one writer and one typed finish |
| [Tools](#tool-dispatch) | Review aliases and fallback into ordinary execution | Small `Tool`, explicit reviewed dispatch, separate State and child-read authority |
| [Journal](#journal-operations) | Combinations of optional arguments and weaker fallback methods | One operation for each independent decision, same durable evidence |
| [Repository](#repository-observations) | Parsing rendered text to make decisions | Typed results first; existing text renderers as consumers |

Use [validation](#validation) and [round policy](#round-restrictions) independently.
Prefer concrete values and generic borrowed visitors in scans, `dyn` at real
host boundaries. No per-delta future, clone of the transcript or new runtime.
Keep no_std/alloc, minimal and stateless cuts. Measure before adding indirection,
caches or dependencies.

## Agent entry

At `6af45d4c` the shipped calls look like this. For the **replacement**
and the exact callback and accepted-answer semantics, use
[the common Rust surface](AUTHORING.md#one-way-to-ask-one-kind-of-result).

```rust
// Current direct calls, before the proposed caller migration.
let turn = agent.prompt("Summarise this change.", cancel_text, on_event).await?;

// Select a provider for this submission. Omitting using() uses the default.
let request = Generate::new(&parts).using(&selected).output(output);
let result = agent.generate(request, cancel, observe).await?;
if let Some(answer) = result.answer() {
    for part in answer.parts() { /* accepted final content only */ }
}
```

- Borrow one ordered input and one output contract. `Generate::text(&str)`
  covers selected or structured text without allocating a parts vector.
  Bind `OutputSchema` to the intended final text payload. Keep native settings
  typed at the adapter. Reject a wrong binding before admission; no public
  `Any` or unvalidated JSON map in the new builder. Preserve the existing
  provider-specific settings through a checked adapter. For example, let
  `aw-providers` bind its `AdmittedRequest` to a `Generate`; keep any type
  erasure inside that boundary. Do not make Core depend on HTTP profiles.
- Translate `TurnOptions`, the single PNG and prompt-plus-parts **once** at
  existing SDK ingress, preserving prefix order and conflicting-input errors.
  Migrate Rust callers to the canonical form. Keep `prompt` as a thin text
  projection, not a parallel implementation. Move `prompt_from` callers to
  `generate_from(source, request, cancel, observe)`; reject a missing
  explicit selection before any callback or admission.
  Only a trusted host can supply provenance; never encode it, a step gate or
  credentials in generation settings. Keep Actor gating internal.
- `Result` reports API errors. A returned Turn can still be cancelled,
  incomplete or failed. `answer()` borrows only a completed, accepted final
  round. Never interpret `Ok`, a nonempty accumulated `Turn.answer` or a paid
  send as a successful answer. An empty last round after progress is incomplete.
- Keep **observation**, **delivery** and **control** distinct. For `generate`
  use a synchronous, infallible borrowed observer for permitted progress.
  Materialise an owned `AgentEvent` only for a retaining consumer. Provisional
  delivery goes through the bounded fallible output path, never the observer.
  Respect output gates before either sees content. Keep cancellation and Hook
  `Next`/`Defer` explicit. Preserve `prompt` callback error behaviour at its
  adapter; failed notification after commit cannot undo or repeat an effect.
  Reuse the [same loop](../../../crates/aw-agent-core/src/agent.rs) throughout.

## Repository observations

Reuse [typed walking](../../../crates/aw-tools/src/filesystem/walk.rs) and
[bounded grep](../../../crates/aw-tools/src/search.rs). One scan, two consumers:
the current renderer and callers that need evidence without parsing labels.

```rust
// aw_tools::search
pub fn grep_with<B: MetadataBackend>(
    backend: &B,
    options: GrepOptions<'_>,
    cancelled: &dyn Fn() -> bool,
    visit: impl FnMut(GrepItem<'_>) -> Result<ControlFlow<()>, GrepError<B::Error>>,
) -> Result<GrepSummary, GrepError<B::Error>>;

pub enum GrepItem<'a> {
    File { path: &'a str },
    Count { path: &'a str, hits: usize },
    Lines { path: &'a str, lines: &'a [GrepLine<'a>], gap_before: bool },
}
```

- Borrow unescaped projected paths and one bounded group of line descriptors
  (one-based number, logical `&str`, primary flag). Reuse descriptor storage.
  `Continue` accepts the entire item. `Break` stops *before* it. A first item
  that cannot fit is a limit error. Discard provisional visits on scan error.
- Summarise authorised entries examined, files started, content bytes returned
  to the matcher (including non-text), emitted primaries or files, next offset
  and `Incomplete` reasons. Context does not advance offsets. No next offset
  does not prove complete coverage. Actual failed/partial reads, source digest,
  containment and cursor authority stay with the backend and owner.
- Preserve `grep` text, label escaping, separators, status reserve and encoded
  ceiling. Bound typed delivery by raw path and line bytes, page and context
  counts. The caller budgets its own encoding. Never split a context group.
- Fix [`read::window`](../../../crates/aw-tools/src/read.rs) without a new
  argument. A first line that cannot fit fails; a later oversized line returns
  the whole prefix with `has_more`. Never mask an observed I/O, cancellation or
  invalid-text error. Use one classifier for skipped and returned lines.
  Qualify form-feed compatibility before tightening; never weaken the default
  binary guard to fit one host. Preserve unnumbered CRLF, count raw bytes
  separately from logical lines, leave mid-line continuation to `read::page`.
- Keep work limits separate from output capacity. Report gaps between
  noncontiguous context groups explicitly. For [ranked discovery](../../../crates/aw-tools/src/filesystem/discovery.rs)
  share the bounded selection. Compute continuation from accepted rows in
  each projection. Do not stream candidates before ranking or collect all grep hits.
- Share a private checked offset window where semantics agree. Count only
  accepted units, reserve the actual footer before writing and never promise
  a next offset that cannot be requested under the cap. At exhaustion report a
  limit or incomplete coverage, not EOF. Do not turn a line, hit, ranked entry
  and byte range into a universal cursor. Check the renderer's minimum at
  ingress, not a raw one-byte minimum for a labelled page.
- Move [Graph status](../../../crates/aw-tools/src/filesystem/direct.rs)
  next to the existing primary status. Pass typed completion, continuation
  and receipt facts through the direct result to batch dependencies. Never
  infer them from an English footer. Likewise give [job replay](../../../crates/aw-tools-adapter/src/job_runtime.rs)
  a private disposition for unavailable evidence. Send and Cancel recheck
  the canonical target by disposition, not by comparing an error message.
  A wording change cannot affect scheduling or grant access.

### Selection on admitted text

A contained reader may authorize a different set of UTF-8 files from AW.
Share the line algorithms, **not** the decision to open or classify a file.
Available in `aw-tools` under `read`, without a filesystem backend:

```rust
// aw_tools::read
pub struct TextWindow<'a> {
    pub raw: &'a str,
    pub first: usize,
    pub lines: usize,
    pub has_more: bool,
}
pub fn select<'a>(
    text: &'a str, first: usize, lines: usize, max_bytes: usize,
    stop: &(impl Fn() -> bool + ?Sized),
) -> Result<TextWindow<'a>, ReadError>;

// aw_tools::search
impl LineMatcher {
    pub fn literal(pattern: &str) -> Result<Self, QueryError>;
    pub fn regex(pattern: &str, ignore_case: bool) -> Result<Self, QueryError>;
    pub fn matches<'a, 'text: 'a>(
        &'a self, text: &'text str, stop: &'a (impl Fn() -> bool + ?Sized),
    ) -> impl Iterator<Item = Result<GrepLine<'text>, ReadError>> + 'a;
}
```

- The caller admits a complete bounded `&str`, verifies source and revision,
  hashes raw bytes, checks cancellation and charges the actual read, including
  skipped, failed or nonmatching work. A form feed can be acceptable there.
  Never retry a failed `window` or `grep_with` using a weaker classifier.
  Keep the [default guard](../../../crates/aw-tools/src/text.rs), containment
  and streaming I/O errors unchanged.
- `select` borrows one contiguous whole-line slice. One-based first line,
  positive count and cap, checked offset work as for `read::window`. Empty at
  start gives an empty window; past EOF, cancellation or an oversized first
  line fails. A later line that cannot fit leaves a whole prefix and
  `has_more`. This flag means a suffix, not a skipped prefix. No numbering,
  LF join, line vector or mid-line cursor. Share the whole-line fit decision
  with the streaming reader without making that reader buffer the file.
- Charge `raw.len()` including actual terminators. `raw.lines()` and match
  rows omit LF and CRLF, preserve a lone CR and have no phantom trailing
  line. `alpha\r\n` costs seven bytes and has one five-byte logical payload.
  A caller requiring a nonempty range rejects an empty window.
- Compile once per query. Reuse bounded grep pattern validation and matching;
  literal is exact, case-sensitive substring search. Yield one borrowed
  primary per matching line in file order, no context or path. Check `stop`
  while scanning nonmatches too; terminate on the first error. Bound input
  before scanning. The owner stops at its hit/byte limits, may look ahead
  one match to prove truncation, and must not infer coverage after stopping.
  Keep file ordering, cross-file budgets, digest, output escaping and context
  obligations with their current owners. No implicit authority in a match.

## Validation

```rust
// aw_agent_kernel::turn
impl ProposedCall<'_> {
    pub fn validate(&self) -> Result<(), Error>;
}

// aw_agent_core
impl<'a> OrderedMessages<'a> {
    pub fn new(messages: &'a [Message]) -> Result<Self>;
    pub fn groups(&self) -> impl Iterator<Item = &'a [Message]> + '_;
}

// aw_agent_core::json
pub fn object(bytes: &[u8], max_bytes: usize, max_depth: usize) -> Result<Value>;
```

- Reuse one lexical predicate for proposed, authored and hosted call IDs and
  names. No normalisation. Leave uniqueness and prior-ID checks to the batch
  and history owners.
- [`validate_messages`](../../../crates/aw-agent-core/src/lib.rs) checks
  pending membership. Keep that compatibility contract. `OrderedMessages`
  is a checked borrow, not another history. Share field and budget checks;
  pair exactly N immediately following results in call order. Reject reused
  IDs across the supplied strict history; the owner checks omitted IDs.
  Borrow keys. Yield a singleton or the original proposal plus its results
  as one slice. Trim and budget on those groups without another pairing pass.
  Historical names need not be offered again. This does **not** prove exact
  result text, name, order against a ledger, or retry eligibility.
- Require one complete JSON object. Check raw bytes before parsing and
  container depth on descent (root one). Reject repeated decoded keys in all
  nested objects, including in arrays, before insertion. Use one serde visitor
  and enforce compact argument size separately with `limits::json_size_within`.
  No normalised reparse or raw input in errors. Keep typed wire readers typed.
- Use original schema, answer, event and fully joined argument bytes.
  [`OutputSchema`](../../../crates/aw-agent-core/src/output_schema.rs) remains
  optional. Compile once. Check local and selected codec support before sending:
  `minLength`, `maxLength`, `minimum`, `const`, bounded equivalent `pattern` and
  enforced `format` only. Reject unsupported assertions, never strip them.
  A valid answer is not role eligibility or approval.

## Round restrictions

A Prompt callback cannot express a different allowed set after a tool result.
A per-call validator cannot detect two individually valid but dependent calls.
Provide one optional trusted policy via `AgentBuilder::round_policy`:

```rust
pub enum Proposal<'a> {
    Final,
    Calls(&'a CallBatch),
}

pub trait RoundPolicy: Send + Sync {
    fn narrow(&self, round: Round<'_>, visible: NativeToolVisibility<'_>) -> Result<()>;
    fn check(&self, round: Round<'_>, proposal: Proposal<'_>) -> Result<()>;
}
```

- `Round` borrows identity and declarations, with Turn ID, one-based round
  and remaining calls at entry. No mutable registry, credentials or new grant.
  Use one verified starting snapshot. Both methods are synchronous, effect-free
  and fail closed. No policy means no extra work beyond the existing path.
- After steering, derive eligible declarations from current grants, selection
  and Prompt restrictions. Reuse `restrict_visible` with a fresh scoped borrow;
  never keep a Prompt capability or rerun Prompt hooks every round. Freeze
  the resulting ordered slice before per-round admission. Reuse it for request
  checks, encoding, declaration evidence, hooks and admission. Don't clone
  unchanged schemas. An empty offer can retain valid history (`HistoryOnly`).
  A retry cannot widen the offer. Pin the original registrations and grants;
  recheck before provider dispatch and tool entry, including after setup.
- Check the complete original proposal after envelope/declaration checks and
  before per-call callbacks. Check the effective group again only after a
  revision, before any `ToolRevised` or `ToolStarted`. Preserve
  `ToolRevisionPolicy` and exact originals. Core passes `Calls` only for a
  [checked nonempty batch](../provider-contracts-2026-12-20/MULTIMODAL.md#one-terminal-decision),
  `Final` only for a validated answer (including media-only).
  No empty-slice sentinel. Refusal, partial output and invalid proposals are
  not finals. A veto stops the Turn without another send; it cannot retract
  previews. Stage content if disclosure depends on the verdict.
- Example host rule: independent reads against the same starting facts or a
  separately approved singleton write. No sibling creates another's evidence.
  Reject a mixed or dependent group before effects. Group size and scheduling
  width are independent. Keep the existing [Agent preflight, approvals and waves](../../../crates/aw-agent-core/src/agent.rs).

## Tool dispatch

Keep `Tool::spec`, `validate` and `execute(ctx, args)` sufficient for an
ordinary tool. Remove [review fallbacks](../../../crates/aw-agent-core/src/tool.rs)
at its source. One optional enrollment, two **required** operations:

```rust
// Tool::native_approval(&self) -> Option<&dyn NativeToolApproval> defaults to None.
pub trait NativeToolApproval: std::any::Any + Send + Sync {
    fn approve<'a>(
        &'a self, invocation: &'a InvocationContext, owner: &'a AgentExecutionBinding,
        call: &'a ToolCall, binding: &'a ToolBindingSnapshot,
    ) -> JournalFuture<'a, ()>;

    fn execute_approved<'a>(
        &'a self, call: NativeToolCall<'a>, arguments: &'a Value,
    ) -> ToolFuture<'a>;
}
```

- Remove `native_write_approval`, `NativeWriteApproval`, the forwarding
  `Tool::execute_approved` and `requires_native_write_approval`. For a
  Write-only query check both enrollment and the exact registered effect.
  Move `NativeToolWrite` users to `NativeToolCall`.
  Migrate [reviewed Write and Process](../../../crates/aw-tools-adapter/src/approval.rs)
  together. Approval precedes intent. Only the exact registered implementation
  gets the original call after acknowledgement. Consume it against the same
  tool and argument references, binding, owner, deadline and live grant.
  Missing enrollment, direct execution of a reviewed tool or a substituted
  call fails closed. No fallback to `execute_write` or `execute`.
- Retain `execute_write` for unreviewed native State work; it still requires
  the separate writer grant to publish. Ordinary writes need no State grant.
  Keep the scoped `NativeReadPort` for authored children. Reject simultaneous
  review and child-read enrollment before intent instead of selecting by
  branch order. No implicit fallback from a requested child-read dispatch.
  Keep source claims, sandboxing and the original effect barriers.
- Keep factual `ToolRecord` separate from `ToolOutput::model_content`. Fit
  UTF-8 and **one** truncation marker once at the projection boundary. Don't
  append another in [jobs](../../../src/agent_jobs.rs) or infer truncation
  from a literal suffix. Preserve complete JSON or return a bounded failure.
  Keep [MCP blocks](../../../crates/aw-mcp/src/lib.rs) typed and ordered until
  the selected bounded projection. Do not flatten media into text, give it
  new disclosure rights or change the durable tool record.

## Journal operations

Collapse [TurnJournal](../../../crates/aw-agent-core/src/journal.rs) by
**transaction**, not into a generic save function. Use private fields, checked
constructors and borrowed views where the owner need not retain the input.
These Rust arguments are not new serialized records.

```rust
// Selected methods on dyn TurnJournal; unchanged operations omitted.
fn begin(&self, input: TurnAdmission) -> JournalFuture<'_, AdmittedInputSource>;
fn start_invocation(&self, turn: u64, start: InvocationStart)
    -> JournalFuture<'_, JournalAppend>;
fn finish<'a>(&'a self, end: TurnSettlement<'a>) -> JournalFuture<'a, ()>;
fn validate_context<'a>(&'a self, check: ContextCheck<'a>) -> JournalFuture<'a, ()>;
fn prepare_context<'a>(&'a self, read: ContextRead<'a>)
    -> JournalFuture<'a, PreparedContextBlocks>;
```

- `begin` replaces `begin_with_*`. Move `TurnStart` with the exact optional
  harness, trusted source, opening comparison evidence and pending context.
  Represent uncaptured vs captured (even empty). Only a capture may carry a
  projection. Compare and consume in the original admission transaction;
  return the admitted source, not the submitter's retry label.
- `validate_context` identifies owner, destination, segment, proposed harness
  or already-admitted Turn explicitly. The last checks both retained pin and
  current segment together. An absent segment still requires the
  segment check. `prepare_context` replaces `additional_context*` and
  the captured read; return ordered blocks and capture under the same gate.
  Preparation is repeatable and never consumes. Check before host disclosure.
- `start_invocation` accepts only a typed start and its exact attempt proof.
  Distinguish ordinary from opening retry following a settled refusal. Only
  the latter may return the owner's budget deferral; never dispatch on it.
  Route all starts through this path, including [delegated budget accounting](../../../crates/aw-store-sqlite/src/journal/delegated.rs).
  Guard against bypass via generic append and double reservation.
- `finish` moves the Turn with optional failure evidence and borrows indexed
  source updates. Retain paid settlement even on lost attachment authority.
  Keep `append` for ordinary receipts, `append_authored_tool_start` returning
  its exact record, and `acknowledge` distinct. Forward owner identity, output
  gate, binding and retry checks through wrappers. Small journals retain a
  plain path: `admission.into_plain()?` returns the existing start and
  source only when no stronger evidence is required. Reject unsupported
  requirements **before** the effect, never by dropping fields at finish.
  Preserve [JSONL](../../../crates/aw-store-jsonl/src/lib.rs) and [Store](../../../crates/aw-store-sqlite/src/journal.rs)
  semantics, including writer epochs and compare-and-swap.

## Settlement and lifecycle

- `Tool::execute` returns one factual result within `ToolContext` limits.
  Reuse Core's fair-share calculation for a demonstrated pre-approval preview.
  Do not duplicate its constants. Keep `RawPageBytes` and `SerializedResultBytes`
  distinct. A domain page with more rows need not be a truncated tool output.
- `TurnJournal::append` sees the original `Assistant` and ordered `ToolFinished`
  receipts. Match the full accepted group, not the last callback or end of a
  wave. Verify status, identity, revisions, source and exact projected results.
  A child receipt cannot replace its parent. Preserve each fact even when
  publication fails. Gate the successor on the complete verified group and the
  same live owner claim. No transaction across I/O. No new batch executor,
  journal, completion callback or queue. Keep progress separate from evidence.
- One round may have multiple AW attempts; one invocation may span several
  physical sends. A metered rejection, a correction returning two reads, then
  a final answer: two rounds, three sends, two tool calls. Reserve and settle
  each send once. Keep actual wire identity separate from declaration evidence.
  Corrections stay in the adapter before returning an accepted reply, never in
  the policy. Reuse `AuxiliaryExecutor` where one-shot work already fits.
- [Response and send boundaries](../provider-contracts-2026-12-20/RESPONSES.md)
  keep per-send metering separate from logical retries.
- **Direct SDK only: [open exchanges](CONTINUITY.md#sealed-successor-not-transcript-replay).**
  Reuse `RetryClaim` and `bind_claimed_retry` for supported operations. Do not broaden [answer-only retry](../../../crates/aw-agent-core/src/agent/tool_checkpoint.rs)
  or expose `resume(Vec<Message>)`. `Agent::continue_exchange` requires a live
  claim bound to the exact prefix, request, declarations, prior IDs, receipts,
  remaining budgets, branch and writer generation. Revalidate sources and
  authority. Unknown effects or payment without a sealed successor require
  reconciliation, not replay.
- **Held: [Store transfer](CONTINUITY.md#restartable-session-erasure).**
  Use the enrolled Host erasure port, not a public delete by ID.
  One operation ID bound to tenant, root, scope and generation. Fence stale
  workers and readers before restartable cleanup. Cover children, branches,
  queued inputs, context, attachments, outputs and derived indexes. Protect
  unrelated shared assets and permitted settlement records. Require suppression
  independent of restored backups. Distinguish fenced from complete. Archive is
  only a viewer preference.

## Migration boundary

- Update Core, providers, inference, Store, JSONL, tools adapters, hosts,
  CLI, SDK, harness trials, fixtures and examples together. Update the SDK
  guide and migration notes in that change. Compile minimal external-style
  implementations. Delete replaced Rust entry points once in-tree and sample
  users are ported; do not keep an old implementor trait underneath the new
  one. Consumers pinned to an earlier release stay on that release until
  explicitly upgraded. No automatic dependency or version change.
- Preserve ordinary text behaviour, existing profile/TOML inputs, historical
  readers, durable identity, receipts and wire formats. Check capabilities
  before admission. Deny unsupported rich operations, don't down-convert.
  Rust source changes do not authorise a schema migration, new replay,
  product rollout, paid traffic, publishing or deployment.
