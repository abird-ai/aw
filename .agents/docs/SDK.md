# Rust SDK

## Submit ordered text and media in Rust

Choose the authorized account/model before constructing a live Agent:

```rust
let mut agent = Agent::builder().provider(selection).build()?;
let turn = agent.prompt("What changed?").await?;
if let Some(text) = turn.answer().and_then(|answer| answer.text()) {
    display(text);
}
```

Use `Agent::builder().model(provider, options)` to register a local provider
with explicit options instead. Neither path opens a database. A request
does nothing before polling. Add `.cancel_on(&stop)`, or `.cancel_when(future)`
for other cancellation sources. Drop is abandonment, not rollback.

- `.on_event(report)`: borrowed, fallible lifecycle observer. No previews.
- `.on_preview(render_delta)`: provisional text only; clear on every exit.
- `.on_output(deliver)`: alternative combined sink, after the observer.
  A failed delivery cannot reverse an effect or an already settled Turn.
- With `typed`, derive `Deserialize, JsonSchema` for closed input/output
  objects. Use `OutputSchema::of::<Review>()?`, `.schema(&review)`, then
  `review.decode(&turn)?` on the **same** checked contract. No repair call.
  `structured-output` alone supports explicit `OutputSchema::from_slice`
  and `.typed::<Review>()`. For an in-memory managed Session use
  `session.turn(&selection).schema(&review).run_next().await?`.
  Recorded Inputs own their original options; don't override them at
  execution or resume.
- `tool::read(...)?.project(...)` registers a trusted Rust function's public
  result. Grant its exact actor, name and Read source separately. See the
  [executable example](../../crates/aw-agent-core/tests/authoring.rs).

Use `generate`
for explicit selection, schema, provider settings or ordered content.
Enable `prompt-media` on `aw-agent-core` and `aw-providers` for the full set
of accepted input formats. A `prompt-image` build supports the smaller image
path. Validate original bytes once; cloned media share immutable storage.

```rust
use aw_agent_core::{Generate, Part, PromptMedia};

let before = PromptMedia::from_bytes(before_jpeg)?;
let after = PromptMedia::from_bytes(after_webp)?;
let parts = [
    Part::Text("Compare the two screenshots."),
    Part::media(&before),
    Part::Text("Here is the updated screen."),
    Part::media(&after),
];
let request = Generate::new(&parts).using(&selection);
let result = agent.generate(request).await?;
if let Some(answer) = result.answer() {
    for part in answer.parts() {
        // Final content only, in logical order.
    }
}
```

- Default output is text. For an explicitly capable in-memory provider, use
  `request.output(OutputSpec::allow([Text, Audio]).require([Audio])?)`
  with `aw_agent_core::{OutputSpec, ContentType::{Text, Audio}}`. This permits
  audio alone or audio with text; neither a caption nor progress counts as
  audio. A stock text codec does not acquire mixed output support just
  because it accepts media input. No automatic storage or remote transfer.
- `result.record()` retains the outcome and receipts even on a returned failure.
  `answer()` is absent unless the final round completed successfully. A
  successful API return is not proof of acceptance. Never assemble a final
  answer from previews or treat a text projection as the complete mixed result.
- `TurnOptions::generate(prompt)` converts existing SDK options at ingress.
  A nonempty ordinary prompt precedes the explicit parts. Begin with a media
  part directly in `Generate::new` for media-first input. The provider locates
  the original user message with `options.projected_user_message(context.turn_id,
  messages)`, including on follow-ups. History carries text and MIME labels,
  not authority to send those bytes on a later Turn. Durable media input
  requires the [original private Actor Input](BROWSER-WORKSPACE.md#attach-media-to-a-private-prompt).

For [OpenRouter inline audio and video](../../crates/aw-providers/README.md#send-inline-media-to-openrouter),
use `openrouter` or `openrouter-responses`. A generic OpenAI-compatible
profile does not opt into the OpenRouter dialect. A selected snapshot can
rule out an input even when the adapter can encode it.

Native Ollama has a single caption and an ordered image list. Use one
leading string (ordinary prompt **or** first text part) followed by PNG or
JPEG parts, or send the images alone. The interleaved example above needs
a different adapter. Text after an image, extra text parts, audio and
video are rejected, not flattened. The Ollama Cloud preset stays text-only.

`selection.validate_turn_options(&options)` checks the adapter and its recorded model facts without a network request. An application can use this to decide whether to offer transcription, frame sampling or another model. `agent.generate(request.using(&selection)).cancel_on(&stop).on_event(observe)` submits through the explicitly selected provider and repeats admission against its current grant. Unknown model capabilities can still produce a refusal from the endpoint. The [CLI matrix](CLI.md#r12--machine-readable-stdout-and-stdio-rpc) lists the supported media for each stock adapter.

With the optional `structured-output` feature and a compatible Responses target, set `TurnOptions.output_schema` using `OutputSchema::from_slice(schema_bytes)`. Keep the selected schema and call `schema.answer(&turn)` to read the validated JSON or distinguish a refusal, incomplete response or validation failure. The invocation records retain reported usage.

For [one live HTTP Turn](#resolve-a-session-model-policy) on other compatible
HTTP adapters, use the same schema plus a generation override:

```rust
use aw_agent_core::TurnOptions;
use aw_providers::config::{Protocol, RequestOptions};

let mut options = TurnOptions::default().with_generation(RequestOptions {
    schema_protocol: Some(Protocol::Chat), // or Messages, Gemini, Ollama
    ..Default::default()
});
options.output_schema = Some(schema.clone());
selection.validate_turn_options(&options)?;
```

The [native codec](../../crates/aw-providers/README.md#select-a-strict-final-answer)
must match. The model must permit the `request` writer for `options`,
including for a Responses schema without a generation override. A
snapshot advertising strict output support does not grant permission.
Gemini and Ollama require tools off and no tool history.
Chat and Messages can stream progress beside a tool call. Even valid
JSON from that round is not the answer. If the final reply stops
normally without JSON, `schema.answer(&turn)` returns
`Some(StructuredAnswer::Invalid)`. Refusal and truncation remain
distinct from validation failure.
This request-only choice does not extend durable Input, OAuth or attachment
support.

For a private SQLite Actor Input, the owner pins the schema with the keyed admission. After settlement, an embedding with `aw-store/structured-output` can call `store.web_receipt_with_result(&actor, &request_id)?`. The optional result carries `Option<StructuredAnswer>` and a `UsageSummary` for the original Turn. A missing token count means a provider round omitted that metric. With a same-user socket, an attached Rust client can read the same receipt without retaining the prompt or opening SQLite.

```rust
let reply: serde_json::Value = client
    .call(aw_client::Command::PromptReceipt { request_id })
    .await?;
let receipt = &reply["receipt"];
```

`aw attach --server-socket PATH --attach-receipt REQUEST_ID` performs this same read. The owner advertises `prompt-receipt` in its native hello. [Browser submission and recovery](BROWSER-WORKSPACE.md#request-a-structured-final-answer)

An eligible native attachment can also submit a strict schema on its original
Actor Input. Check the owner snapshot's `structured_answers` flag. Prepare the
ordinary `PromptInput`, set its optional `output_schema` JSON value, and submit
through `Command::Prompt`. The same schema must be included in an exact
`Command::PromptStatus` lookup. A missing field retains the text-only contract;
a supplied null or unsupported schema is refused. [Native attachment and machine-readable submission](LOCAL-PROTOCOL.md#submit-and-observe-an-exact-prompt)

### Decode interleaved output in a Rust provider

For a finite in-memory response with a known part count, use
`ModelOutput::indexed` **instead of** ordered writes. Requires a media
output request and `prompt-image` or `prompt-media`. For example, with
a PNG received before its caption:

```rust
let mut parts = out.indexed(2)?;
parts.start_media(1, "image/png", png.len())?;
parts.start_text(0, caption.len())?;
parts.bytes(1, 0, &png[..split])?;
parts.text(0, 0, caption)?;
parts.bytes(1, split, &png[split..])?;
parts.seal(1)?;
parts.seal(0)?;
```

- Use zero-based logical indices and exact decoded byte lengths. Supply
  nonempty, contiguous fragments per part; offsets count bytes even for
  text. Decode base64 and incomplete UTF-8 units in the codec.
- The writer reserves the shared answer budget before allocation. Seal each
  part once. The inspected MIME must match exactly. A rejected write poisons
  the whole attempt. Dropping the handle does not publish a prefix.
- Return the real provider terminal and usage. Only an answer candidate
  releases fully sealed parts in logical order to normal acceptance checks.
  No new HTTP dialect, durable storage, Tool replay or live stream.

## Submit an immediate Session Input

For an attached, unfrozen in-memory Session with the original local
provider selection, submit one untargeted Input on the ordinary drive:

```rust
let input = Input::follow_up("Compare").attach(clip).text("with this change");
let turn = session.turn(&selection).input(sequence, input)?
    .on_preview(show_delta).cancel_on(&stop).run_next().await?;
```

Use a fresh `NonZeroU64` from the Actor’s self-Message sequence. Text alone
needs no media feature. Ordered parts need the corresponding input support,
not `realtime`. The Runtime requires synchronous unchanged admission and an
idle, unheld inbox. No replacement for durable admission, no pending text
projection, no targeting another Turn. Lost responses do not authorize retry.

## Submit a timed demonstration

With `aw-agent-core/realtime`, bind an in-memory Session to its current
selection. Supply already encoded clips, not device handles. The host
must authorize the exact endpoint generations, scope, principal, site,
destination and permitted use. The Actor Envelope must also allow a
microphone. Construction opens no device or network connection.

```rust
let mut updates = session.watch()?;
let mut call = session.conversation(&selection)
    .input(window)
    .input(microphone)
    .input(pointer)
    .open(authorize_route)?;
let stop = call.cancellation(); // hand to the UI before capture
let mut take = call.begin_input(sequence)?;
take.push(microphone.id, audio_time, audio)?;
take.push_window(window.id, video_time, video, frame_times)?;
take.point(point)?;
take.text("Why does this jump?")?;
let turn = take.submit(cut).await?;
```

- To configure ordinary callbacks before submission, use
  `take.seal(cut)?.on_event(observe).on_preview(show).run_next().await?`.
  Sealing performs no dispatch. Dropping it releases the take. Drive
  cancellation is additional to device/consent withdrawal.
- Each `realtime::Track` declares a unique binding ID, source and byte
  reservation. Use one complete segment per selected media track, up to
  eight tracks and 32 MiB of media. Supply normalized times relative to
  the take, exact cropped window geometry and pointer presentation time.
  The source adapter owns clock calibration, masking, encoded frame
  validity and decoded limits. `push_window` additionally checks a trusted
  complete frame index and aggregate pixel budget. Points on indexed windows
  must match a presentation timestamp. `timeline.frames(id)` is absent for
  an unindexed clip; bare timestamps do not prove decoded frame identity.
- The provider must accept the combination in `preflight_capture`.
  Ordinary preflight still sees no prompt bytes or points. Use
  `call.request().timeline()` for the mapping into the original ordered
  parts. Revalidate the admission after setup and before disclosure.
  A reference clip supplied by `attach` follows the timed segment.
- `sequence` belongs to the Actor's monotonic self-Message sequence,
  including controls. An idle, unheld mailbox and unchanged synchronous
  admission are required. No pending text fallback. A missing reply is
  not permission to retry. Use a new sequence for each take. Between takes,
  `select_inputs(&tracks)` rechecks the complete route; use fresh increasing
  IDs for new sources. Cancel the binding immediately on consent loss.
- `call.present(&turn, part_index, endpoint, authorize)?` borrows one
  released part of the current answer. Use a short, repeatable endpoint
  check. Recheck with `presentation.check()?` before output; reporting
  `queued_through` and `presented_through` also rechecks the route, current
  selection and endpoint. Flush on denial or
  `interrupted().await`: Stop, a new take, a route change or explicit
  `call.stop_playback()` fences the old response, not its settlement.
- For a final text part, `call.speech(&turn, part_index, endpoint, authorize)?`
  returns borrowed text and the same `Presentation`. Authorize the **combined**
  synthesizer and speaker route for both `Text` and `Audio` on every check.
  The Actor must allow a speaker. Recheck before synthesis and playback;
  report actual sample positions. The application supplies the synthesizer,
  consent, cancellation and any separate dispatch or payment record.
  No preview, Tool result or implicit read-aloud.
- A silent video needs no microphone or placeholder text. Choose
  `.response(spec)` for non-text output. The accepted Turn owns the
  answer, not an implicit speaker or recording. This finite path does
  not enable browser capture, transcription, continuous sharing, remote
  duplex, queued media or paid transport.
  [Executable journey](../../crates/aw-agent-core/src/control/tests/capture.rs).
- For an independent in-process view, take `session.watch()?` before
  borrowing the drive. Read `updates.next().await?`; opt in to transient
  text with `.previews(true)`. Keep `updates.cursor()` after applying a
  snapshot. A stale `.after(&cursor)` or a lagging reader gets `Gap`;
  rejoin with a fresh snapshot. Counts describe the Runtime inbox, not
  durable Queue contents. Use the Host Event and receipt APIs for history.
  Detaching the viewer cannot stop a Turn or acknowledge an effect.

### Highlight one window without control

Before attaching the Session, register `realtime::Guide::new("highlight")`
under an exact trusted-host **Write** grant and matching Actor Envelope.
After `take.push_window(...)`, opt in for this take only:

```rust
let mut overlay = take.guide("highlight", window.id)?;
let (turn, ()) = tokio::join!(take.submit(cut), async move {
    loop {
        match overlay.next().await {
            Ok(Some(mark)) if surface_still_matches(mark) => draw_highlight(mark),
            Err(error) => { report_viewer_error(error); break; }
            _ => break,
        }
    }
    clear_overlay();
});
let turn = turn?; // a viewer failure doesn't abandon the Turn
```

- The admitted adapter uses `request.guide_window("highlight")` and
  `request.timeline()` to identify the target. A proposal supplies the take
  key, window ID, zero-based presentation frame and cropped pixel `x`, `y`.
  A changed target, invalid frame or expired viewer cannot publish a mark.
  The ordinary Tool receipt confirms queueing, **not** display. As with
  other Tools, proposed arguments (including coordinates) enter in-memory
  Turn history. Only offer guidance if that disclosure is authorized.
- `next` coalesces replacements. Before deferred rendering, check
  `overlay.current()?` again. Match the original timestamp, crop, scale and
  focus. Clear and drop the viewer on dismissal, error or mapping change;
  clear on Turn end. Don't cover consent or Stop, capture the overlay as
  input, or convert a highlight to an application action.

## Inspect a contract without starting a host

With `aw-control/schema`, `catalog::lookup("jobs.read")` returns the Control version and JSON Schemas for the parameters and success payload. Check the bound host’s `system.describe` for method availability. On MCP, `tools/list` also describes the target kinds offered by this connection. A finite mutation checks the issuing Agent's current authority at the owner. A valid v2 envelope for an unimplemented method receives `unsupported` / `not_started`.

`Method::result_schema()` describes the serialized success payload. For `jobs.read`, the attached client decodes a `StreamPage` and checks its target, stream and byte range against the request.

## Choose a Session Store

Use `aw-store` with `sqlite` (default), `jsonl`, or `postgres`. Disable
default features when selecting a non-SQLite backend. Storage features
never open a network connection at startup. The CLI and rich Host services
retain their existing backend requirements.

```rust
let store = aw_store::Sqlite::open(directory).await?;
let sessions = store.sessions(&principal);
let page = sessions.list(None, 32).await?;
let branch = sessions.create("Review", binding).await?;
let mut session = controller.attach(agent, branch.journal(), verify_input)?;
let turn = session.turn(&selection).run_next().await?;
```

- `Jsonl::open(directory).await?` uses the same API. The local facade
  runs blocking opens, Session operations and JSONL Turn journal I/O on
  bounded Tokio workers. A detached waiter does not roll back a write.
- `list(page.next.as_ref(), 32)` continues only when `next` is present.
  Pages contain 1–128 requested items in creation order; visibility is
  checked again. A position is not a snapshot or an authority token.
- `sessions.open(session_id, branch_id).await?` returns a checked view
  and its original journal. Consume them together with `branch.journal()`.
  No request disclosure, checkpoint recovery or automatic replay.
- For a private SQLite, JSONL or PostgreSQL branch, prepare
  `let request = aw_store::Fork::new(branch.view(), title, operation_key)?;`
  before consuming the branch. Use a fresh nonzero random 128-bit key.
  `sessions.fork(&request).await?` checks the exact idle source head and
  creates a distinct Session without copying live work. A repeated key
  does not replace the destination. After an uncertain commit, inspect
  the original destination; its locator alone does not prove success.
- [PostgreSQL](../../crates/aw-store-postgres/README.md) requires an
  explicitly provisioned application namespace. Bind a trusted pool with
  `Postgres::from_pool(pool, namespace).schema("aw").open().await?`,
  then `store.sessions(&writer)?`. Only plain single-owner text Sessions
  on `main` are supported. No stock migration, queue, shared authority,
  automatic failover or full Host parity. For atomic workflow linkage,
  `store.in_transaction(&mut tx)` supports `create(&writer, title, binding)`
  and `fork(&writer, &request)`. Both return provisional coordinates; open
  only after commit. On a blocked head use
  `sessions.inspect_active(id, "main", turn).await?` under the current
  writer. Inspect the original receipts and possible detached result. No
  claim transfer, acknowledgement, attachment or replay.
- [Borrowed admission](../../crates/aw-store/tests/admission.rs) uses
  `EmbeddedSqlite::new(namespace).in_transaction(&tx)` or
  `postgres.in_transaction(&mut tx)`. The **application** owns reservation,
  grants, original request commitment, workflow, commit and reconciliation.
  `admit(&intent, reservation)` is provisional. On any failure roll back;
  after an uncertain commit inspect the exact operation, never send again.
  `check_writer` holds the writer fence. For an application-owned ticket,
  `WorkflowInput::check_submission` distinguishes a new local text link
  from the same saved key. Lock the exact authorized ticket, CAS the link
  and enforce key uniqueness. This is not a Queue receipt or a wake.
  Use [shared transitions](../../crates/aw-store-api/src/transition.rs)
  directly with other native records under the same lock or CAS.

## Open a local SQLite Store

`SessionStore::open` takes `owner.lock` exclusively. It initializes a fresh
Store from [schema.sql](../../crates/aw-store-sqlite/schema.sql) or reopens a Store
with AW's unchanged `application_id` and `user_version = 81`. All older
schemas are refused, not migrated. Preserve the old State and supply a new
private directory to start fresh.

`SessionStore::open_trusted_local_direct` requires an existing v81 Store on
a supported local filesystem. Direct peers share `owner.lock` with one
another, never with the owner/service. They cannot create or restore a
Store. See [State](STATE.md) for backup and recovery boundaries.

## Discover local Agents

For an already-open trusted Store, `store.project_list(&caller, None, 64)?`
returns the caller's active Project refs and names without enrolling the
caller. Pass one `canonical_ref` to `store.agent_list(&caller, project, after, limit)?`
and inspect an exact result with `store.agent_get(&caller, reference)?`.
Page after the last visible ref in the same scope. A cursor is not authority.

For a bound caller use `service.agents().list(&context, None, after, limit)?`
and `service.agents().get(&context, ".")?`. These also recheck origin
View. The [local CLI](CLI.md#discover-local-agents) and stdio share the
caller-relative Agent projection, not raw journal or ACL records.
Both list and get hide `active_turn` when the caller cannot read its
sources. An absent Turn number does not establish that the Agent is idle.

## Select a local Agent for startup

`store.agent_execution_binding(&caller, reference)?` resolves a visible
Agent, not permission to start it. For a trusted [local owner](CLI.md#start-a-local-agent-by-ref),
use `store.select_local_agent(&caller, reference, None)?`. It returns
private configuration and a `LocalAgentStartup` pin for the original
Store generation, branch and writer epoch. Keep the journal locators
private. Selection neither activates a runtime nor runs a Turn.

`PersistentSession::open_local_agent` uses `store.activate_local_agent`
to recheck owner, disclosure, local target, archive state, admission and
writer with the exact branch read, then checks the original destination
and layout without transfer. A native harness selection cannot fall back
to stock execution. A native open revision permits preflight of a held
Agent, not activation. The approved Git host must still verify its live grant,
open explicitly and activate through `activate_with_source`.

For [standalone MCP Inspect](CLI.md#serve-an-existing-agent-over-mcp)
with a canonical origin, `store.local_agent_startup_binding(&caller, &pin)?`
rechecks the same branch, writer, history and Sandbox boundaries without
issuing a journal handle. Compare the saved binding without transfer.
The CLI uses the existing Control read routes with no live Actor, finite
Job manager, Queue wake or harness activator. Every lookup still checks
current disclosure. Driving profiles verify the exact Agent and writer
before registering the live owner.

The [submission example](../../examples/sdk-mcp-tasks/README.md) separates
the saved origin (`--agent-ref`) from the expected target (`--agent`).
Send and opaque Task polling use Tasks. Recovery by operation key uses
Inspect with the original canonical origin, never another Send. A missing
receipt is not proof that nothing happened.

## Inspect staged Inputs and work

For an exact Agent read, use
`service.agents().get_with_summaries(&context, ".")?` or, in trusted
direct mode, `store.agent_get_with_summaries(&caller, reference)?`.
One Host admission covers one Store snapshot, including current origin
and target View. The result is an `AgentInspection`:

- `agent`: the caller's Agent snapshot. As in Jobs, losing access to the
  active Turn's source hides both `active_turn` and `work`.
- `inputs`: the staged plan's `inputs_rev` and `staged` count. Counting
  reads no draft bodies, IDs or author identities. Editing a draft can
  change this revision without changing the count or Agent `rev`.
- `work`: the original `Option<AgentJobActivity>`. This requires the
  original Session owner and readable Session tree, even for an Agent
  manager. `None` is not an empty Queue. `queued` counts outstanding
  Inputs for this branch, not staged drafts. `current_turn` is the
  running Turn or the next Session allocation, not an admission.

Use [Events](#observe-agent-changes) for plan invalidation and
[Jobs](#discover-the-active-turn) for work observation. Neither summary
is a permission or a replacement for an operation receipt. Lists, plain
`get`, mutations and stdio keep their existing projections.

## Inspect an Agent's audience

Use `service.agents().access_list_with_audience(&context, ".")?` or
`store.agent_access_with_audience(&caller, reference)?` for a trusted
local read. The Host charges once and checks current origin View and
target Manage in the same Store snapshot. `AgentAccessInspection`
contains the exact `canonical_ref`, existing `access` snapshot and
`audience`:

- `principals` counts the owner and distinct View grantees. A group
  counts once, even when empty. This is the unexpanded set used for
  disclosure checks.
- `active_viewers` counts distinct active users across those principals
  under the original source ceiling. It requires active Domain membership
  for the inspecting caller and [roster authority](#inspect-principals-and-groups)
  for **every** group. A private roster or more than 4,096 membership
  rows before deduplication yields `None`, never a partial count.
  Agent viewers themselves need not be Domain members.

Group edits can change the count without changing Agent `rev`, `acl_rev`
or the manager's own `access_generation`. Refresh rather than treating
any of these as a roster version. The count grants no access and never
replaces the disclosure checks on a fork or ACL expansion. Plain
`access_list`, Control and stdio do not expand rosters.

## Change an Agent offline

On the existing exclusive Store, use
`store.agent_change_keyed(&caller, &reference, change, request_id)?`
with the authenticated local caller, exact `aw_control::AgentRef` and
`aw_store::AgentStateChange`. The Agent is both origin and target.
This is not an Actor binding. Fresh changes require Manage, the current
Workspace writer and an observed Agent revision.

- `Admission { state, rev: Some(rev) }` changes future admission only.
  No driver, Queue wake, legacy pause release or source execution grant.
- `AccessSet { principal, permissions, rev }` requires an existing active
  Domain Principal. `Some` replaces the direct grant with a nonempty
  set including View. `None` removes it. No enrollment, owner change
  or roster privilege. New disclosure still checks accepted Inputs,
  source ceilings, HistoryGrants and Share where required.
- The [offline commands](CLI.md#change-admission-or-access-offline) prefix
  IDs with `cli:agent:` and use the [same receipt owner](#retry-an-agent-state-change)
  as bound changes. Retry on the original interface. Even a successful
  no-op binds the ID. Replay checks current disclosure without applying
  the mutation or resolving the grantee again. `None` acknowledges a
  committed operation without a visible snapshot.

## Edit the selected Agent title

Use `store.branch_agent_snapshot(&caller, session_id, branch_id)?` for an
exact private journal selection, or `service.agents().get(&context, ".")?`
for a bound caller. Keep that canonical ref and revision. Bind a live
Actor's original writer epoch with `context.with_agent_state_writer_epoch(epoch)`.
Then `service.agents().edit(&context, ".", snapshot.rev, title)?` checks
Manage, writer and revision in the Store. A successful edit increments
Agent revision once and emits `changed` with `{"aspect":"title"}`, not the
title text. Reread the Agent under current View.

For a user-approved generated edit, pass
`AuxiliaryJournalHandle::for_agent_title(&handle, &snapshot.canonical_ref, snapshot.rev, epoch)?`
to the ordinary tool-free title request. Admission checks the exact
selection, Manage, revision and writer without replacing provider checks.
Settlement and publication are separate. After a completed response,
normalize the candidate and edit with the **original** context and revision.
Do not refresh the revision to force a write or repeat a paid attempt.

## Discover the active Turn

On a Linux owner with `--server-control --server-control-agent`, attach to the saved Agent ref and check `client.supports_agent_observation()`. Call `client.jobs_get(origin.clone())`. In a `JobSnapshotValue::Agent`, `agent.active_turn_ref()?` yields the exact `TurnRef` when a readable Turn is running. Save it for subsequent Turn-scoped requests. A conditional read using the Agent snapshot’s `version` can wait for a change while the Agent is idle. MCP Inspect and Work select this read with `--mcp-observe-agent`. Inspect also serves the current snapshot at `aw://origin/job`. [Runnable example](../../examples/sdk-client/README.md#discover-the-active-turn)

For native `jobs_get`, choose one comparison:

- `jobs_get({ref, rev, wait_ms})` returns compact status. Use the owning Agent’s numeric revision, even for a Turn. A different revision returns immediately. A later Turn can advance it without changing the earlier Turn’s outcome.
- `jobs_get({ref, after, wait_ms})` compares a visible snapshot. Read without either selector to obtain the initial snapshot and `version`. Durable clock and file Jobs accept only this form of comparison. Attached clients always compare snapshots.

Native Agent and Turn status uses the same disclosure checks as versioned snapshots. Group changes can revoke access without changing the Agent’s revision. A device or identity change can invalidate a version, even for a retained Turn whose source depends on another user. Archiving the origin Workspace can hide the target’s harness. These commits wake pending reads on the same Store. After `stale`, request a fresh snapshot without `after`. Neither a revision nor a version grants access. Agent View alone does not reveal the owner’s Queue.

For native Jobs and model history-source navigation, `aw::agent_jobs::resolve_agent_reference` resolves `^` to the current Agent’s visible parent, never the parent of another branch in its Session. A history fork alone establishes no parent. Resolution does not authorize a subsequent read or operation; attached clients still use their canonical refs.

The model `agent` constructor binds the parent Turn and ToolCall ID to the **literal** `from` selector. Retrying `from: "."` with the equivalent canonical ref conflicts. Exact replay checks current visibility of the original child without resolving the selector again, selecting an account or starting another Turn. Older fork receipts that recorded only a resolved ref cannot prove the spelling. Inspect the original child instead of submitting a new call.

For native direct-parent controls, `SessionStore::subagent_for_child_branch` checks View on both ends of a delegation, the existing Session access check, and the exact child branch. A readable root without a relation returns `None`; a sibling of a delegated child is refused. The Session-level inventory method is not a control check.

## Filter private inputs in a live Agent

Use `aw::input_history::{Origin, Source, View}` on a **trusted host**.
Use `generate_from` with explicit selection when the host knows the submission path.
For Actor Inputs, steer and interrupt, `AgentSessionController::with_input_sources`
resolves the exact Turn and authority segment. Return the default for missing
evidence. Never infer human origin from the role, principal or text.

```rust,ignore
let source = Source::new(Origin::Automation).with_tags(["plugin:ralph".into()])?;
let request = options.generate("continue").using(&selection);
agent.generate_from(source, request).cancel_on(&stop).on_event(observe).await?;
let history = agent.input_history();
let prompts = history.recall(agent.turns(), View::UserMessages, 128);
for input in history.select(agent.turns(), View::Tag("plugin:ralph")) {
    // input.text borrows the original; input.turn includes the full Turn.
}
```

- Filter only the corresponding **already authorized** history. `UserMessages`
  includes human updates in mixed Turns. `UserTurns` selects only Turns with
  exclusively human inputs. `Mine(actor)` also requires an exact human actor.
- Tags are optional, at most 16 ASCII `namespace:value` strings of 96 bytes
  each. They cannot set origin, approve a request or change permissions.
- The opening Input uses `turn.actor`. An incorporated steer or interrupt
  has its own source and optional actor, never the opener's by default.
  A SQLite retry uses the original opening attribution both live and on
  reload. Labels stay outside provider requests, public digests, `HistoryState`,
  compaction and JSONL.
- On reopen, pass the matching SQLite `SessionHandle` to
  `agent.load_history(view.history, Some(Arc::new(handle)))?`. This cannot
  retarget an already-bound Agent. For a fork, use a fresh execution
  identity or `PersistentSession::apply_with_retry` with host-selected scope.
  The [private journal](STATE.md#private-input-attribution) restores sources
  only for the authorized idle branch and exact ordered Inputs. Inherited
  labels also require current View on the original Agent and source access. A stale,
  busy or mismatched projection supplies no labels. Missing evidence,
  including a cold load of serialized history alone, means `Origin::Unknown`.
  `inherit_input_sources` cannot override even an empty journal projection.
- `handle.read_owned_input_history()?` returns the current idle owner's
  history and its private sources in one read snapshot, without activating
  the Agent. Check `Turn::same_inputs` before using positions in an existing
  transcript. [Browser search](BROWSER-WORKSPACE.md#find-and-reuse-a-prompt)
  returns only matching positions and origins, not another transcript.

## Edit and follow a native submission

Use the SQLite handle that owns the journal, not a second open. Bind
once, then clone a client before taking an exclusive Turn drive:

```rust
let session = controller.attach(agent, journal, verify)?
    .with_inputs(handle.clone())?;
let inputs = session.inputs();
let queued = inputs.enqueue(Input::follow_up("Review this"), "review-12").await?;
let outcome = inputs.wait(&queued).cancel_on(&leave_view).await?;
```

- The original Host must still claim and drive work. Publication, inspection
  and waiting never start a driver. Do not wait in the only driving task.
  `handle.inputs(writer_epoch)?` is the independent Store client. Use
  `inputs.receipt("review-12").await?` to recover the original submission
  after reconnecting. Or use `status_keyed(key).await?` and
  `wait_keyed(key).cancel_on(&stop).await?` without a live reference.
  Keys are scoped to the original self-Send, not an arbitrary child.
  For a paired singleton Add and Send, the synchronous Store call
  `handle.followup_delivery(add_key, send_key, writer_epoch)?` verifies
  both operations and returns the same private `inputs::Status` in one
  snapshot. This is the [terminal delivery check](CLI.md#manage-a-pending-follow-up),
  not an execution selection.
- Edit a working copy with `input.replace_text(part, byte_range, words)?`;
  commit with `inputs.edit(&observed_draft, input, key).await?`. Keep
  provisional transcription local. A stale revision never retargets an edit.
  With ordered media, `input.replace_parts(range, parts)?` inserts,
  replaces or removes occurrences after checking the proposed sequence.
  `input.move_part(from, to)?` moves one to its final index without copying
  bytes. `input.bind_immediate(&mut options)?` returns the matching Actor
  payload. This does not enable queued media.
- `let mut edit = inputs.dictate(&draft, range).await?` pins a UTF-8
  selection before recognition. `edit.transcript.partial(0, words)?`
  replaces a caption; `confirm(0, final_words)?` seals that span. Supply
  successive ordinals and spacing. Identical finals are idempotent.
  `edit.save(key).await?` rejects silence, unconfirmed words, invalid
  streams and stale plans. Drop to cancel before saving. For a standalone
  Input, feed `let mut transcript = Transcript::default();` and use
  `Input::follow_up(transcript.finish()?)`. No microphone, automatic Send
  or parsing of speech as commands.
- `stage`, `drafts`, `read`, `edit` and `enqueue_draft` use plan revisions.
  `enqueue` combines a keyed Add and exact Send; interruption can leave
  an unsent draft. Reuse the same key and content. Only native singleton
  self-authored untargeted text can be published here. Targeted controls
  require the live receiver. Unsupported parts fail before staging.
- `stage_at` and `move_draft` use `Placement::Before(&anchor)` or
  `Placement::After(&anchor)` in the observed plan. Use `set_intent`,
  `remove_draft` or a single `change_draft` to combine text, intent and
  ordering edits. Changing a draft is not retargeting a published Send.
- To steer instead, pull the observed item, change intent, then send
  from the Host Store lane. Use the same private writer for all three:

  ```rust
  let draft = inputs.pull_keyed(&queued, pull_key).await?;
  let intent = Intent::Steer { turn };
  let updated = inputs.set_intent(&draft, intent.clone(), edit_key).await?;
  let writer = context.with_agent_state_writer_epoch(epoch);
  service.inputs(&runtime).send_draft(&writer, &inputs, &updated, send_key)?;
  ```

  A failed control never restores the old delivery or silently starts
  another Turn. For a confirmed self-Send, inspect
  `inputs.control_delivery(pull_key, send_key, &intent).await?` or
  `inputs.wait_control(pull_key, send_key, &intent, &stop).await?`.
  For a directly staged draft use its Add key instead of `pull_key`.
  A matching boundary or response alone does not prove an answer.
- `list().await?.pending()` shows editable rows, not implicit selection.
  `inputs.read_pending(&item).await?` opens a private working copy at that
  revision. The original remains runnable: `replace(&item, edited)` must
  still win against moves, edits and claims. To stop delivery, use `pull`.
  `move_before`, `move_after`, `replace` and `remove` require observed
  Queue revisions; refresh after a conflict. `edit_queue` applies an
  ordered batch atomically, one change per subject. `hold(&queue)` and
  `resume(&queue)` compare the observed Agent revision. Neither starts
  work nor overrides a separate pause. `pull` saves the selected
  draft. `pull_head` also requires it to be the actual eligible head at
  commit. Repeating the observed ID and revision looks up its draft,
  never the next item. No blind or empty pop receipt in v81.
- For a caller key use `pull_keyed(&item, key)` or
  `pull_next(&observed_queue, key)`. Recover a lost response with
  `pulled_draft(key)`; refresh the plan before editing a stale result.
  `recover_unstarted(&submission)` requires proof of no Run under the
  prior owner's fence. It cannot recover a possibly dispatched request.
- `status` and `wait` follow the exact content across moves. Even an
  equal-text replacement supersedes the original. Cancellation detaches
  the wait only. Check `Status::Settled` for status, attachment and
  dispatch evidence; `Inspection` never authorizes a retry.

## Gate an action and observe its result

```rust
use aw_agent_core::{hooks::{model, tool, turn}, Hooks};

let handlers = Hooks::new()
    .before(model::prepare(), |cx, attempt| {
        check_account(&attempt.identity)?;
        Ok(cx.next())
    })
    .before(tool::call().writes(), |cx, proposal| {
        Ok(if protected(proposal)? { cx.deny() } else { cx.next() })
    })
    .on(tool::finished(), show_receipt)
    .on(turn::finished(), show_disposition);

let mut agent = Agent::builder().provider(selection).hooks(handlers)?.build()?;
```

Alternatively use `controller.with_hooks(handlers)?.attach(agent, journal, verify)?`.
Install a single ordered set. Trusted native gates must be short and
nonblocking. `next()` continues checks, never grants an effect. A required
decision error or panic refuses the candidate. Observers are synchronous
and infallible at the interface; panics cannot roll back facts.

- For Runtime Messages the host can use `runtime.add_actor_hook(&owner,
  recipient, epoch, registration)?` instead of a global `add_hook`. The
  exact recipient and generation scope ends at retirement. Explicit edits
  fence deferred continuations. Authenticated Cancel cannot be vetoed.
- `turn::start()`, `input::admit()`, `context::prepare()`, `step::decide()`,
  `tool::call()` and `tool::result()` use the native Hook chain. Only an
  authenticated managed continuation port can defer. A system prefix is
  bounded, a revision still requires host authorization, and `project`
  changes only the model view after the Tool receipt.
- `model::prepare()`: invocation metadata before each Agent admission,
  including a proven non-dispatch retry. Not a network-send notification.
  `model::admitted()` reports Agent admission; `model::finished()` observes
  an attempt receipt, not billing confirmation. Gate selection changes
  with `model::switch()` and discrete input descriptors with `media::transmit()`.
- `approval::request()`, `child::start()`, `child::accept()` and
  `context::compact()` gate their respective native operations. Use
  `tool::batch_finished()` for one completed proposal group, not each
  internal read wave. These selectors do not enroll a remote approval
  service or authorize an external command.
- `before(turn::finish(), ...)`: direct, in-memory text only, without Tools,
  compaction, frozen harness, delegated or resident execution. Withholds
  previews and broadcast deltas; only an accepted answer is released.
  A refusal, failed review or Stop retains factual usage, not candidate
  text. Incompatible paths refuse rather than bypass review.

## Review one private action

Use an explicitly enrolled SQLite policy owner. Construct
`approvals::Action::new(effective_call, consequence)?` and commit its
`request_sha256()?` in the ordinary local Ask. Keep the issuer and live
wait with the executor, not the reviewer:

```rust
let reviews = handle.reviews(writer_epoch)?;
let session = controller.attach(agent, journal, verify)?
    .with_approvals(reviews.clone())?;
let approvals = session.approvals();

// Original executor, after committing the exact Ask:
let waiting = reviews.present(original.clone(), action, &stop, check_grant).await?;

// Authenticated view, independent of the Agent borrow:
let page = approvals.pending().await?;
let request = selected_request(page.items())?;
let receipt = approvals.decide(request, decision, request.decision_key()).await?;
```

Choose `ApprovalDecision::ApproveOnce` or `Deny` explicitly. Keep the displayed
reference for `approvals.receipt(request).await?` after a lost response.
An opposite vote, another binding or a closed pending request fails.
The key identifies the original vote; the reviewer cannot mint another.
Dropping `waiting` retires the display, not the durable admission.

`parent.with_child(creation_key, child)?` composes explicitly supplied
private reviewers from one live Store (up to 32 clients). Show
`request.path()` with the action. Use the composed client for the vote;
it checks each private creation edge and the original service again. No
ambient discovery or delegation of the parent's approval rights.

The executor checks `waiting.wait().await?`, revalidates Stop, live grants
and the exact effective action, then uses the original
`policy_admission_consume_approval_once` under its existing authority
boundary. A vote is not dispatch. Recovery reads the original policy
fact; no new display or execution on restart. Browser, remote and
provider approval identities are not interchangeable with this channel.

## Offer a specialist

Use an explicit public description. A direct specialist gets a fresh
conversation on each call, not the reviewer's previous messages or event
subscribers. Only its released text (or your typed projection) goes to
the parent model. Use the same live provider selection on both sides.

```rust
let reviewer = Agent::builder()
    .provider(selection.clone())
    .instructions("Review correctness. Report concrete problems.")
    .build()?;
let review = reviewer.as_tool("review", "Review one change")?;

let mut policy = ToolPolicy::default();
policy.permit_host(selection.identity().actor.clone(), "review", &ToolEffect::Process)?;
let mut parent = Agent::builder()
    .provider(selection.clone())
    .tool_policy(policy)
    .tool(review)
    .build()?;
let turn = parent.prompt("Check this diff").await?;
for child in turn.delegations() {
    inspect(child);
}
```

- For a common task schema, filter before offering:
  `Agents::new().insert(review)?.select(&["review"])?.as_tool()?`.
  Grant the resulting `delegate` Process, not a catalog member's name.
  For individual signatures use named Tools. Registration alone grants nothing.
- `ranked(&allowed, limit, score)` scores only authorized metadata.
  `search_tool(&allowed, name, description, limit)` offers a separate
  metadata Read. It retains neither implementation nor worker slot. A
  retired placement or revoked grant fails the matching result, without
  substituting a lower-ranked entry. Neither grants dispatch.
  Use `agent.subscribe_delegations()`
  for best-effort progress. Match the root Turn and slot to the returned
  delegation; an invocation event alone proves neither send nor settlement.
- With `typed`, use `.input(|q: Query| Ok(Input::follow_up(q.change)))?`
  and `.schema(&contract).project(|r: &Review| ToolOutput::text(&r.summary))?`.
  The parent checks local provider support for each granted specialist's
  answer schema and fixed Tool offer before its first request and again
  when binding the call. The child checks its actual history and filtered
  Tools at execution. The mapper sees the effective arguments once. A
  failed projection never justifies repeating the original work.
- For per-Agent local state, `tool::read_factory(name, description, make, project)?`
  takes a synchronous, effect-free constructor for a typed Read function.
  The first authorized execution creates its handler. Fresh Agents keep
  the original registration, schema and grants, not the handler instance.
  With `structured-output` alone use `tool::read_factory_with_schema(name,
  description, contract, make, project)` with a compiled `TypedSchema<A>`.
- Local definitions support nested specialists and explicitly reusable
  trusted function Reads. The parent and each subtree retain their own
  attempt and call ceilings. The maximum local depth is four. No journal,
  private Tool lease, delegated provider or managed Actor in this profile.
- `Turn::delegations()` is live host evidence, not a second durable history.
  Follow parent indexes, not call IDs alone. An unsettled attempt has unknown
  dispatch and cost. Do not infer zero usage from a missing receipt.
  [Executable examples](../../crates/aw-agent-core/tests/specialists.rs).

### Choose a worker

Use the Host's `Child` offers and exact grant generation. Prepare a
distinct child Session. Bind the parent to its actual group, then call
`parent_group.place(&parent, &child, &target_group, review, generation)?`.
The short `generation` callback returns the current authorized generation
or an error. To authorize another call, pass the offer back to `place`
with another prepared Session. Each call pins the next one-use lane
before its batch starts. No substitution on denial or exhaustion.
Install the Tool under the parent's explicit Process grant. Opt the worker image into `resident::WithSpecialists`.

`WithParent` reserves another lane of that same group. `Own` uses the
selected private group; `Shared` uses the authorized group. A wrong or
full group fails before execution. No listener fallback. The owner controls
requests, receipts and result projection.

For repeated model-only calls in `WithParent` or `Shared`, keep the target
in an `Arc<Group>` and install one offer:

```rust
let review = parent_group.place_each(&parent, &first, &target_group,
    review, current_generation, next_private_session)?;
```

The first lane is reserved up front. During batch preflight the trusted
`next_private_session` supplies a **new** memory Session in the same cohort
for each additional call. Never block, launch, use persistent Sessions or
reissue an identity, even after a rejected batch. Independent lanes require
both different Session IDs and different canonical references. This applies
across a batch and to all live or retiring slots in a group. Inspect
`delegation.worker` on the root Turn for the exact in-memory binding, not
an execution permit. `Own` and nested branches still require preparation.

For a nested offer, build from the leaves up. Bind a fresh in-memory branch
in its prepared group, install only independently placed specialists, then
consume that branch once:

```rust
research_group.bind(&research, &mut researcher)?;
let check = research_group.place(&researcher, &checker, &research_group,
    check_source, checker_generation)?;
researcher.register_host_tool(Arc::new(check))?;
let offer = root_group.place_nested(&root, &research, &research_group,
    researcher, ("research", "Check documentation"), research_generation)?;
```

Here the checker uses `WithParent`: its parent is **research**, not root.
Register and grant the returned offer separately (named or in a catalog).
The original Turn accounts for all attempts under each ancestor's limits.
A spent branch releases unused reservations. No copying a live group,
implicit replenishment, journal transfer or independent workspace claim.
[Worker example](../../crates/aw-host/tests/component_workers.rs).

### Continue a private child

The Host binds the original creation and one observed revision. Use a
trusted `CallContext` with the current Project writer epoch. Select on
the host Store lane. Save both operation keys before submission.

```rust
let agents = service.agents();
let reviewer = agents.collaborator(&context, &creation_key, runtime.clone())?;
let submit = reviewer.as_tool("review", "Submit a review", &selection, send_key.clone())?;
// Register on the selected direct parent; explicitly grant Process.
// Inspect the original delivery, including after a lost response.
let delivery = agents.child_delivery(&context, &creation_key, &send_key)?;
```

Alternatively consume the binding directly with
`reviewer.submit(Input::follow_up(text), send_key).await?`. The worker
keeps its existing conversation, scheduling, budget and grant checks.
Use a fresh selection and key for a new request. No automatic resend.
After releasing the root, `agents.wait_child_delivery(window, &creation_key,
&send_key).await?` follows a confirmed Send. Use `context.for_request`
for one budget charge, Stop and an absolute deadline. Timeout only detaches
observation; reinspect the same keys.

This Tool confirms **submission only**. The parent need not hold an
execution root waiting for the child. The original host can observe an
exact journaled Turn separately; check attachment, status, reconciliation,
dispatch uncertainty and truncation before using a result. A missing
receipt is not proof of non-dispatch. An edited Input cannot supply the
original answer. Neither publication nor inspection switches the
application's foreground recipient. The [handoff example](../../examples/sdk-client/README.md#recover-a-handoff-between-two-children)
fences the old recipient before sending and changes its own routing only
when the original review is attached and verified.

## Select MCP capabilities independently

```rust
let docs = aw_mcp::Mcp::http("docs", endpoint)
    .allow_tools(["lookup"])
    .allow_prompts(["review"])
    .allow_templates(["document"])
    .allow_resources(["docs://review/result"])
    .connect().await?;
docs.tools().install(&mut agent)?;
let messages = docs.prompts().get("review")?
    .arg("path", "src/lib.rs")?.resolve().await?;
let rows = docs.resources().read("docs://review/result").await?;
```

`docs.resources().templates().await?` lists selected names. For an
advertised `docs://review/{name}`, select both the template name and the
**exact expanded URI**. There is no wildcard grant.

```rust
let rows = docs.resources().template("document")?
    .arg("name", "result")?.resolve().await?;
```

For delayed review use `resolve_pinned().await?` on a prompt or template,
or `docs.resources().read_pinned(uri).await?`. Inspect `source()`,
`revision()` and `rows()?`. The revision identifies the connection's
selection, **not** a remote content version. `project` checks that selection
before and after a synchronous, effect-free mapping:

```rust
let prompt = docs.prompts().get("review")?.arg("path", path)?
    .resolve_pinned().await?;
let input = prompt.project(|source, rows| reviewed_input(source, rows, &skill))?;
```

The application owns `reviewed_input`, including the local Skill selection
and permission to reuse each field. Keep assistant messages out of factual
history. Recheck disclosure at actual use; a local projection is not a grant.

For stdio use `Mcp::from_options(options)?`. All handles use one
selected connection. Host resource reads are not model grants. Read
only the selected names and URIs. Treat messages as untrusted data with
their original roles and source. No automatic prompt injection, storage
or model call. A change invalidates the original selection, not a reason
to reconnect automatically. `docs.source()` identifies the connection's
Tool source. `docs.revoke()` invalidates selected data and installed Tools;
it cannot undo an already dispatched effect. [Stdio example](../../crates/aw-mcp/tests/connected.rs).

## Inspect the current Agent's mailbox

For a SQLite Session owner with Agent View, `handle.input_activity()?`
returns outstanding entries in mailbox order before priority and fairness,
up to eight recent terminal
deliveries and the latest native Run on this branch. None of these reads
open Queue ciphertext or acquire execution custody.

- `accepted_executions` maps accepted, unfinalized request IDs to their
  witnessed Runs. Like `delivery.execution` on a terminal receipt, a match
  requires original journal admission and current source disclosure. Missing evidence is **unconfirmed**, not failure or
  permission to retry. Check status, attachment and dispatch uncertainty
  separately. Never assign `latest_run` to an Input by position.
- `handle.control_progress(&fact)?` checks the exact current steer or
  interrupt and the authorized original Turn. `ControlProgress` separates
  the Turn status from the exact boundary's model admissions, starts,
  confirmed non-dispatches and responses. None proves a model answered
  the control. No boundary on a terminal Turn leaves an
  accepted control unconfirmed, never a new prompt. For self-sent local
  updates only, `handle.stale_control_draft(add, send, intent, epoch)?`
  checks the entire opening journal and returns literal text without
  changing any receipt. Never treat a missing boundary alone as proof.
- `needs_reconciliation` reports an inspection requirement; reading the
  flag doesn't acknowledge anything. Check `handle.pending_retries(32)?`
  for due times, current attempt ceilings and head position. Check
  `handle.head_recovery_notice()?` for a failed-head hold without reading
  action payloads and `handle.next_chat_budget_block()?` for a current
  limit. None of these reads reserves work.

Use `add_keyed_with_disposition` to distinguish a fresh draft from a
replayed receipt. Only attribute a fresh submission through
`service.inputs(&receiver).with_followup_source(source)` before `send_keyed`.
A singleton self-authored Followup from the same Agent retains its source,
including one tied to a specific Turn. Replay cannot relabel it. Only
`Followup { after: None }` qualifies for the native editor or move anchors.

- The Session owner can edit, move, pull or discard an eligible unclaimed
  local follow-up with its Queue ID, exact revision, Manage and current
  writer epoch. `pull_pending_input` commits retirement and an encrypted
  staged draft together; `saved_input_draft(id, revision, writer_epoch)`
  reads the original, unedited draft even after reopening. Both require
  a private audience. No private composer autosave is implied. A move retains the label; an edit replaces the payload and
  loses the label even for identical text. `discard_pending_input` can also
  retire an unclaimed, unprotected local `Exact` blocker after its Turn
  has passed. This grants no right to read, edit or resubmit its text.
- `recover_unstarted_input` returns a draft only after inspecting the exact
  [abandoned pre-Run delivery](CLI.md#recover-an-interrupted-queue-delivery).
  Keep the returned string literal, not executable as an editor command.
- After a missed settlement, call
  `handle.reconcile_accepted_input(id, revision, writer_epoch)?`. It returns
  the witnessed `InputExecution`, not a draft. Check `status`: a proven
  failure before dispatch remains unanswered.
  Close the delivery before authorizing a retry or starting a later Turn.
  Neither closure nor inspection advances the Queue.
- For a registered [browser follow-up](BROWSER-WORKSPACE.md#manage-pending-browser-follow-ups),
  the fourth field of `handle.web_followup_queue()?` is a separate
  outstanding delivery, not a pending item. When `draft_available`,
  `recover_web_followup(id, revision)` copies the text non-destructively.
  Confirm the copy in the same private draft **before** calling
  `retire_web_followup(id, revision)`. For a witnessed Run use
  `reconcile_web_followup(id, revision)` instead. All three recheck
  the original registration, predecessor and custody.
- `store.published_followup(&caller, origin, key)?` can show a newer Queue
  revision but cannot claim it or attribute its result to the original key.
  Use `handle.pending_followup_revision(id, revision)?` to select that exact
  revision. Selection neither runs it nor skips earlier eligible work.
  Claim rechecks the idle branch, next Turn, writer, Submit and bound model.

## Page the bound Agent's Turn history

Start the Linux owner with `--server-control --server-control-turn-history`. Check `client.supports_turn_timeline()` and call `client.jobs_list_turns(ListTurnsRequest::new(origin.clone(), 16))`. Save the returned `next_cursor` to continue through the same set of Turns after reconnecting. On the next request assign it to `request.cursor`. A fresh request includes later admissions. If the owner restarts, start a new listing.

The page contains refs in original admission order, newest first. When exact Turn observation is also enabled, use `jobs_get(turn)` for the status, visible result and original harness selection of a listed Turn. MCP Inspect and Work select history with `--mcp-turn-history`. [Runnable example](../../examples/sdk-client/README.md#page-the-bound-agents-turn-history)

## Page a private child’s Turn history

Enable `--server-control-child-history` on the running Linux owner. Call `Client::into_control_for_child_history(&parent, &creation_key)`, take the child ref from `selected_child_history_agent()`, and build the page with `ListTurnsRequest::new(child.clone(), limit)`. Reuse `jobs_list_turns` and its `next_cursor` after reconnecting to the same child on its original live registration. The parent’s creation key identifies the child even when several siblings have the same Turn numbers. [Attached MCP Inspect](../../crates/aw-mcp/README.md#page-a-private-childs-turn-history)

## Process a bounded number of Turn-history pages

On either timeline attachment, `turn_history_pages(request, max_pages)` borrows the client. Each `next().await?` fetches at most one page. For example, this reads up to four pages of 16 Turns starting at the supplied cursor.

```rust
use aw_client::contracts::ListTurnsRequest;

let mut request = ListTurnsRequest::new(agent, 16);
request.cursor = saved_cursor;
let mut pages = client.turn_history_pages(request, 4);
while let Some(page) = pages.next().await? {
    // Application transaction: apply the refs and save the continuation together.
    apply_and_checkpoint(&page.turns, page.next_cursor.as_deref())?;
}
```

Record completion when a processed page has `next_cursor == None`. If the budget runs out with a continuation, pass that cursor to a new pager on the same live timeline. A zero-page budget leaves the checkpoint untouched. If processing fails, discard the pager and resume from the last committed continuation. Until the first page is committed, starting over takes a fresh listing. [Stock consumer](../../examples/sdk-client/README.md#page-the-bound-agents-turn-history)

## Observe an exact Turn after reconnecting

Enable `--server-control --server-control-turns` on the running Linux owner. Save the canonical `TurnRef` and the snapshot's opaque version. Reconnect to its issuing Agent, check `client.supports_turn_observation()` and call `client.jobs_get(turn)`. To compare with an earlier read, pass `after` and an optional bounded `wait_ms` on the same request. An attached MCP Inspect client selects that Turn with `--mcp-turn TURN_REF`.

In a Turn snapshot, `value.job.observation` carries the status and any public result visible to the reader. `value.admitted_harness` describes the Turn's admission. When visible and bound, it includes the immutable harness revision and the binding revision that admitted this Turn. If the call reports a stale version, read a fresh snapshot under current authority. [Runnable Rust and MCP workflow](../../examples/sdk-client/README.md#observe-an-exact-turn-on-the-running-owner)

To request cancellation of that foreground Turn, enable `jobs.cancel` in the owner's `--server-control-writes`. Check `client.supports_turn_cancel()`, retain a new operation key and call `client.jobs_cancel` with that key and the original Turn ref. An `applied` receipt means the owner signaled the running Turn. Recover a lost reply with `client.operation(&key)` and observe settlement with `jobs_get`. An MCP Work attachment also selects `--mcp-turn TURN_REF --mcp-writes jobs.cancel`. [Rust and MCP cancellation example](../../examples/sdk-client/README.md#cancel-the-exact-foreground-turn)

## Recover a direct send after an owner restart

On the running Linux owner, select `agents.send` in `--server-control-writes` and use the bound Agent’s `send`, or its `run` with a bounded read budget. MCP Work independently selects `--mcp-writes agents.send`. [Send from Rust or MCP](../../examples/sdk-client/README.md#submit-to-the-running-agent)

Keep the original operation key, principal, origin and target. When the Linux owner reopens the same SQLite Session, `operations.get` can recover a direct send accepted by its earlier queue driver. A settled Input identifies the exact Turn. Enable `--server-control-turns` for its status, answer and admitted harness. MCP Inspect can recover the key with `aw_operations_get`, then select the recovered Turn with `--mcp-turn` for `aw_jobs_get`. [Runnable consumer](../../examples/sdk-client/README.md#recover-a-direct-send)

An embedded owner driving its own bound Agent can retain the `PreparedAgentSend` across `Service::accept_host_send` and `Service::admit_bound_send`. Acceptance gives the caller a durable Input receipt. If another Input is next, admission returns `QueueAdmission::Idle` and leaves the queue in order. On `Claimed`, run the original Agent with its frozen provider selection inside the returned execution permit. [Native owner workflow](../../tests/host_execution.rs)

A Rust MCP embedding can use `Client::into_mcp_tasks_stream(&origin)` on an owner offering `mcp-tasks`. After the upgrade, its MCP peer negotiates the submission Tasks extension with the original owner. The `aw mcp attach` command provides this bridge for stdio clients. [Connection setup and recovery](../../crates/aw-mcp/README.md#submission-tasks-on-a-running-owner)

## List finite Jobs created by a Turn

When `client.supports_finite_list()` is true, pass the canonical Turn ref and a limit from 1 to 64. The page contains canonical refs for directly published finite Jobs. For example, a background batch contributes one Graph ref. Pass a listed ref directly to `jobs_get` for the original Process or Graph status. The model’s native Jobs tools can also inspect individual nodes.

```rust
use aw_client::contracts::{JobSnapshot, JobSnapshotValue, ListChildrenRequest};

let mut cursor = None;
loop {
    let page = client.jobs_list(ListChildrenRequest {
        turn: turn.clone(),
        cursor,
        limit: 32,
    }).await?;
    for reference in page.children {
        if let JobSnapshot::Snapshot { value: JobSnapshotValue::Finite { job }, .. } =
            client.jobs_get(reference).await?
        {
            println!("{} {} {}/{}", job.job_ref.as_str(), job.state.as_str(), job.finished, job.total);
        }
    }
    let Some(next) = page.next_cursor else { break };
    cursor = Some(next);
}
```

Continue through an empty page if it carries `next_cursor`. With the same caller, origin and live host, the attached Rust client and MCP can resume each other's cursors. The host checks current access to both Agents, Turn history and the original Job publication before releasing each page. If an access grant changes or the target's manager registration is replaced, restart the listing with current authority. Use `events.read` with a committed checkpoint for a crash-recoverable Histate index.

Use the canonical Turn/Job ref across clients. A bare `j:<id>` identifies a Job only on its original native host. A caller-selected hidden Job looks missing, even under a different Turn. An authorized listing can instead ask you to retry if publication preceded exposure.

A finite snapshot reports the exact Job ref, its kind, state, settlement and finished/total node counts. A Job can finish with an unknown outcome. An unresolved journal transition can also report `unknown` while work is outstanding, so use `settled` to distinguish the two cases. To wait for visible status to change, pass the same ref, the returned `version` as `after`, and `wait_ms` up to 30,000. An `unchanged` response retains the version. After `stale`, request a fresh snapshot under current authority. The original manager must still serve the Job. A host restart can make the ref unavailable. Status reads preserve output delivery and acknowledgement credits.

The original Rust owner's `FiniteDetails.nodes` remains a list of
`(NodeStatus, Vec<usize>)` pairs. The coordinates are static dependencies.
[Native Activity](WORKSPACE.md#native-surfaces) additionally displays
the compiled rule and pending predicate at the same manager revision.
This is not scheduler readiness. No change to Control snapshots,
single-node status or output grants.

Native finite `jobs_get({ref, rev, wait_ms})` compares the Job’s numeric `rev`, shared by the root and its nodes. A different revision returns immediately, even while running. A control reservation can advance `rev` without changing the attached snapshot `version`. Omit `rev` to wait for the selected root or node to settle. At the deadline you get current status. An unknown journal ends either wait without proving settlement. Output alone does not advance `rev`; use `jobs_read` with an absolute offset for bytes or writer EOF. Cancelling an observation does not stop the Process.

Native `jobs_read` keeps its original grant and Job namespace while `AgentJobRouter::read` runs. Replacing the router invalidates its answer, including `Ok(None)` for finite fallback. Retry as a new read under current authority. A refused handoff earns no delivery credit.

The model's `jobs_list({ref, scope: "children", limit})` uses the same publications and live Job manager under its tool grant. Native Rust tools can request a structured page with `JobRuntime::list_turn_children_page(ctx, &request)`. Resume a model cursor through that tool path using its original listing grant.

Custom `AgentJobRouter` implementations use `observed_agent_children_page` and `observed_agent_children_scope` for both local and foreign Agent children. Local Turn children use `observed_turn_children_page` and `observed_turn_children_scope`. Use `finite_list_scope` for both local finite rows and anchors. Carry the original observer and any supplied writer through page, row and final proofs; a router without the required hook refuses the request. The lower Store child pager is unchanged.

Use `AgentJobRouterSlot::finite_only(router)` for Store-backed native Tools and local finite Jobs without Agent/Turn routing. This is the SQLite `aw web` configuration. Local Graph nodes remain listable, but the slot never supplies Agent history, foreign Jobs, controls on other Agents or constructor wakes. Replacing the router keeps that restriction. `is_installed()` reports Agent/Turn routing only.

Before Graph footprint reads or shell path checks, an installed `AgentJobRouter` must authorize the caller and pin the configured root with `hold_native_tool_layout`. The stock router checks Agent View and local Workspace writer ownership in the same transaction as the pin. For static grants, this also supplies the direct Tool pin; `hold_native_finite_layout` supplies the finite native and local shell pin. Missing roots and missing guards refuse routed work. The worker or managed Process retains its pin through exit. A pin does not prove closed-descendant containment. Unrouted local work needs no Store pin.

For blocking Tool work, `ToolContext::into_cancellation_check()` moves the invocation and parent cancellation signals into one predicate. Direct filesystem Tools check cancellation at worker entry and at cooperative I/O boundaries. They also recheck the Tool grant captured before queueing, even without a Store router. Revoking and reissuing that grant does not authorize a queued call. Cancellation does not roll back a completed write.

For mutable grants, implement `prepare_native_tool_worker` for direct Tools and `prepare_finite_native_worker` for Graph nodes. Return a `NativeWorkerAdmission` with the pin and a one-shot check. Both workers verify the original router registration on entry. The stock router checks the configured Actor, original writer epoch and access generation, and current Agent, Project and Sandbox admission. It releases the Store connection before filesystem I/O.

Native Graph nodes also recheck the original Job reservation, Tool grant and sealed filesystem scopes. Unpublished release or terminal Events bar new work. Refusal before the operation skips the node.

At synchronous Process spawn the Tool grant and original router registration must still be live.

For best-effort shells, implement `AgentJobRouter::prepare_finite_process_launch` and return a one-shot check for the spawn lane. The default refuses. The native router captures the Job, writer epoch and Actor access generation before queueing. `FiniteProcessLaunch::with_admission` rechecks them and current Agent/Sandbox admission before spawning. A [closed-Process claim](#release-an-unarmed-finite-process-layout) instead arms under the same checks. Neither path holds the Store while awaiting exit.

For mixed roots, `AgentJobRouter::mixed_root_reader` supplies one `MixedRootDraft` with the original producer identities, lookahead and final proof. The old ref-only router callback is gone. A host without a mixed reader lists only its local finite Jobs; restart any old custom-router listing under the supported reader. `JobRootPager::prepare_root_page` fixes the publication cut on the first page. Keep draft rows and cursors private until `finish_root_page` succeeds; the ref-only Store pager is gone. Resume with the same caller, View and, for an admitted caller, writer epoch. After a revoke/regrant or writer transfer, start a new listing. The lower `SessionStore::finite_job_exposures` seek returns currently visible Jobs in reservation order, not a fixed publication cut. Viewing the caller Agent alone does not reveal another Agent’s Jobs.

Agent and Turn child pages order siblings by publication position (newest first), then canonical ref (ascending). The private cursor pairs the position with the original delegation admission or finite reservation to recover the exact ref. An exclusive resume does not require View on the last row. Resuming inside a Graph requires the exact publication and its original manager. If that manager expired the Graph, skip the remaining Nodes and continue with the next sibling. A replacement manager cannot prove expiry, even on the same Session and branch; the page fails rather than reporting an empty result.

For a model or native Agent tree listing (`scope: "tree"`), continue with the cursor from the last page you received. If an ancestor becomes hidden, the next page skips its descendants even if you can still read one directly. Once a page has advanced to a sibling, regranting access does not rewind that cursor. Start a fresh listing to see the restored subtree and Jobs published since the original listing began.

## Cancel a listed Process or Graph

Use the root returned by `jobs.list` for either kind. The bound origin must be the issuing Agent. On the running Linux owner, include `jobs.cancel` in `--server-control-writes`. An attached MCP Work connection must also select it with `--mcp-writes`. Portable finite cancellation requires a persistent Store to retain the operation key across restart. A fresh request needs the original publisher, its native `jobs_cancel` grant and Actor Envelope, current Store Control and the original writer. On MCP Work, Harness or Authoring, inspect the `aw_jobs_cancel` input schema in `tools/list` for finite root support.

```rust
use aw_client::contracts::CancelJobRequest;

// The application saves key, origin and job_ref before sending.
let request = CancelJobRequest {
    target: job_ref.clone().into(),
    expected_revision: None,
};
let receipt = client.jobs_cancel(key.clone(), request).await?;
let status = client.jobs_get(job_ref).await?;
```

`applied` records that the original owner accepted this stop request. Inspect `job.settled` in the finite snapshot for completion, using its opaque version and a bounded wait if needed. Omit `expected_revision` unless you have the native Job sequence. A stale sequence produces a `rejected` receipt. The snapshot version is a separate opaque comparison token.

After a lost reply, reattach to the same authenticated Store, principal and Agent origin. Call `client.operation(&key)` or `aw_operations_get` with that key. A recorded outcome survives retirement of the live Job while the caller can still view the original Turn. An interrupted claim can return `unknown`. Repeating the key recovers the original claim without dispatching another cancellation. Changing the target or revision requires a new intent and key.

## Send text or EOF to a live Process

When the bound host advertises `jobs.send`, address the listed Process root or an exact interactive shell node from a Graph. For a standalone Process, pass `{"command":"cat","background":true,"interactive":true}` to the shell constructor. For a Graph, set `background: true` on the Graph and `interactive: true` on its shell node. Each write needs the issuing Agent's live `jobs_send`, original shell and independent `process.input` grants, and a persistent Store. A Rust host opts in through `LocalToolOptions::process_input`. For an interactive shell on the running Linux owner, give `aw agent` its shell grant, `--tools-process-input`, `--server-control` and `--server-control-writes jobs.send`. An attached Rust client can use that socket directly. For MCP, also select `--mcp-profile work --mcp-writes jobs.send` on `aw mcp attach`. Each write list accepts a comma-separated subset of `agents.send,jobs.ack,jobs.send,jobs.cancel,events.subscribe`, or `none`. Both lists default to `jobs.ack`. Rust embeddings can pass a `FiniteJobWrites` selection for Job methods to `aw::web::serve_local_owner_with_writes` or `aw_mcp::server::serve_stdio_attached_with_writes`. For example, `FiniteJobWrites { send: true, ..FiniteJobWrites::NONE }` selects stdin.

```rust
use aw_client::contracts::{Disposition, ProcessInput, SendJobRequest};

// Save both keys and the target before submitting. Use job.node(n)? for a Graph.
let write = SendJobRequest::Process {
    target: target.clone(),
    input: ProcessInput::Text { text: "hello\n".into() },
    rev: None,
};
let receipt = client.jobs_send(write_key.clone(), write).await?;
if receipt.disposition == Disposition::Applied {
    let close = SendJobRequest::Process { target, input: ProcessInput::Eof {}, rev: None };
    client.jobs_send(eof_key.clone(), close).await?;
}
```

Text is UTF-8, up to 64 KiB, and is written exactly as supplied. EOF closes the writer. An `applied` receipt records the original writer's completion and the native Job revision reserved for that handoff. The child can process the bytes later. Use `jobs.read` for output and `jobs.get` for settlement.

After losing a reply, use `operations.get` with the saved key on the same Store, principal and Agent. A claimed request can report `unknown` while the OS writer is still running. A lost OS result can leave it `unknown` indefinitely, even if a prefix reached the child. Reusing the exact key cannot write the input again. Changing the target, text, EOF or revision conflicts with an existing claim. Requests denied before admission leave the key unused.

### Keep finite controls on the original owner

For an Actor-backed Rust host, set `CallContext::with_agent_state_writer_epoch`
from the trusted Actor. A custom `FiniteJobsRuntime`, like the stock Router,
must compare `matches_agent_writer` with the live owner before a fresh
write, EOF, cancellation, delivery credit or ACK. Recheck the original
publication, writer and grants at handoff.

- Model stdin and EOF require `jobs_send` and the original shell together
  at Actor commit, plus independent `process.input`. Custom Actor gates
  must support `with_authorized_tool_commits` for both bindings.
- A deferred approval cannot cross Store reopen, restore, writer transfer
  or a change to Control or Turn disclosure. Replacing the publisher
  invalidates a prepared Action stop even with the same JobManager.
- If a comparison returns `Stale`, read the exact Job without `after`
  to obtain a new observation. This does not renew approval. Recover
  the original operation separately by key under current disclosure.
  Never send more bytes or another stop request to resolve `unknown`.

## Embed finite Jobs without an Agent

For a local Process/Graph service use `aw_control::job_contracts::FiniteJobs`
(`wire`). With `aw-tools` `job-wire`, `profile.finite()?` checks both the
Toolset and wire ceilings. Use the same profile for the advertised schema
and handler. Keep `with_node_input()` opt-in. Decode duplicate-safe frames
before `parse`. Authenticate the original arguments; parsing is not a grant.

```rust
use aw_control::job_contracts::JobMethod;
use aw_tools::{execution_ref::JobRef, filesystem::job_manager::{
    FiniteJobRead, ReadTarget, ShellNodeDefault,
}};

let jobs = profile.finite()?;
let read = FiniteJobRead::try_from(jobs.parse(JobMethod::Read, arguments)?)?;
let reference = JobRef::parse(read.reference)?;
let grant = host.authorize(&reference)?;
let stream = match manager.resolve_read(&reference, read.view, ShellNodeDefault::Stdout)? {
    ReadTarget::Stream(stream) => stream,
    ReadTarget::Graph(graph) => return host.page_graph(graph, read, grant),
};
// If requested, race wait_for(absolute_offset) with cancellation and the host deadline.
grant.check_current()?;
let page = stream.stage(owner, read.position, profile.resolve_read_page(read.limit)?)?;
let delivery = page.fit(read.encoding, |facts, chunk| {
    projection.try_exact(host.render(facts, chunk)?)
})?.ok_or(NoRoom)?;
grant.with_current_access(|| delivery.commit())
```

- `batch,durable` provide the manager. Set the actual `FiniteJobKind` at
  admission, even for one-node Graphs. `async` adds cancellable waits.
  Readiness means retry staging, not success: a failed spool wakes the reader
  before the producer finishes draining.
  The original Job lease, separately enrolled consumer and Agent grants are
  distinct. Never substitute the producer's lease for an authenticated peer.
- `aw_mcp_protocol::ResultProjection` fixes policy, operation, host timestamp
  and serialized ceiling. `try_exact` returns `None` on size only. The pure
  renderer must preserve each chunk; use its raw continuation, not text
  length. Return the committed value unchanged. `fit` on the MCP projection
  permits clipping and must not be used here. Text pages defer incomplete
  trailing UTF-8 while more bytes can follow. If no scalar fits, retry the
  same offset with a larger raw limit or use base64.
- Dropped projections give no credit. Commit records contiguous delivery,
  not peer receipt, ACK or release. ACK offset zero needs delivery proof.
  Omission means terminal Finish; null is invalid. Discarding unread bytes
  never makes them eligible for a later offset ACK.
  `OutputAckCommitted` means cleanup failed **after** the logical ACK.
- `aw_process::job_sink` (`job-output`) forwards into an existing Job writer.
  For commands without a spool, `launch.capture(CaptureLimits::per_stream(n))`
  takes `SpawnControl` at `spawn`. Record the returned PID before `wait` or
  `stop`. Check **each** byte result as well as terminal and cleanup facts.
  Only `Error::proves_no_start()` establishes a refused launch.

## Read retained Job output

On a host advertising `jobs.read`, pass a Process ref directly or select a Graph node by its one-based coordinate. For a Process, choose `stdout`, `stderr` or `result`. A native file operation exposes `result`. The original Agent must hold the `jobs_read` grant and the original producer grants must still authorize the output. A different Agent can have permission to see the Job’s status while its output stays private.

```rust
use aw_client::contracts::{FiniteJobKind, ReadStreamRequest, Stream};

let (target, view) = match job.kind {
    FiniteJobKind::Process => (job.job_ref.clone(), Stream::Stdout),
    FiniteJobKind::Graph => (job.node(1)?, Stream::Result),
};
let page = client.jobs_read(ReadStreamRequest {
    target, view, offset: 0.into(), limit: 4096,
}).await?;
```

For standalone MCP, `aw mcp serve --stdio --tools-mode read-only --tools-root ./repo --tools-allow read,batch` lets the Agent create a Graph of file reads under `./repo`. Selecting the finite constructor `batch` also grants its standard Jobs controls, including `jobs_read`. Selecting `read` alone supplies file access. The default local tool mode is `off`. Use the usual provider and Session options.

The offset and limit count raw bytes. The default page holds exact UTF-8 text, up to 16 KiB per call and subject to the owner’s configured limit. A byte range that includes invalid UTF-8 or cuts a scalar returns an error. For a split scalar, retry with a byte range ending at a character boundary.

Use `next_offset` to continue through currently retained bytes. If it is absent and `writer_finished` is false, more output can arrive at `offset + text.len()`. Save your offset after processing the page. Retrying the same range reads retained output again, subject to current access and retention. Portable reads leave the producer’s delivery and acknowledgement credits untouched.

## Read binary output

For standalone RPC, bind the original SQLite Agent at startup with `aw rpc --agent-stdio --state-dir STATE --agent-ref AGENT_REF` and the Agent’s existing tool configuration. The stdio owner offers binary reads in its greeting, and `client.supports_binary_read()` also checks the latest `jobs.read` advertisement. Reconnect if the host first enables the profile after attachment. Use `jobs_read_binary` for any retained byte range, including one that splits a UTF-8 character. Rust receives the decoded bytes directly.

```rust
use aw_client::contracts::{ReadStreamRequest, Stream};

let page = client.jobs_read_binary(ReadStreamRequest {
    target: job.job_ref.clone(), view: Stream::Stdout, offset: 0.into(), limit: 4096,
}).await?;
let resume_at = page.offset.get() + page.bytes.len() as u64;
```

On MCP, check the input schema of `aw_jobs_read` for `encoding`, then pass `"encoding":"base64"`. A response containing `"base64":"/wA="` carries the two bytes `ff 00`. Its raw end is `offset + 2`. The byte limit, continuation, truncation and retention fields have the same meaning for both representations.

Rust embedders constructing raw Control results can use `ResultValue::JobsRead(page.into())` or `JobPayload::Read(page.into())`. To inspect a raw result, match `StreamReadPage::Text(page)` or `StreamReadPage::Binary(page)`. The typed `jobs_read` and `jobs_read_for_ack` methods still return `StreamPage`.

The [runnable finite-copy example](../../examples/sdk-client/README.md#copy-a-finite-output-stream) saves each page and its ACK key together, resumes at the saved raw-byte offset, and exports the complete stream offline. On Linux, start the original owner with `aw agent --server-control`. Use `aw attach --server-socket PATH --attach-control-origin` for initial discovery, then `aw attach --server-socket PATH --attach-control-stdio ORIGIN` with the saved Agent ref. Further pages require the original live JobManager. The original Store can recover an ACK after that JobManager exits.

To inspect the same running Linux Process from an MCP client, launch `aw mcp attach --stdio --server-socket PATH ORIGIN` with its saved Agent ref. Inspect can read retained ranges and recover an earlier ACK receipt. Its reads leave delivery credit with the original consumer. [Attached MCP tools and examples](../../crates/aw-mcp/README.md#inspect-a-running-linux-owner-over-stdio)

For acknowledged delivery on an exact node, use `jobs_read_binary_for_ack` in Rust or add `"for_ack":true` on an eligible MCP connection. Text and binary reads for the same consumer and stream share one delivered prefix. The ACK boundary is the raw offset through which your application has processed output.

## Acknowledge output after processing it

For MCP on a running Linux owner, use `aw mcp attach --stdio --server-socket PATH --mcp-profile work ORIGIN`. Work offers credited reads when the bound owner advertises ACK. Inspect is the default. Both profiles can recover an existing receipt with `aw_operations_get`. [MCP Work and recovery](../../crates/aw-mcp/README.md#acknowledge-output-with-attached-work)

When the host advertises both `jobs.read` and `jobs.ack`, use `jobs_read_for_ack` to enroll this consumer on one node stream. Select `job.node(1)?` for a Process or the desired one-based coordinate for a Graph. Delivery starts at byte zero. A later read can overlap a previously delivered page or start at its end. A gap is refused. Ordinary `jobs_read` remains available for inspecting any retained byte range.

```rust
use aw_client::contracts::{AckBoundary, AckNodeRequest, ReadStreamRequest, Stream};

let node = job.node(1)?;
let page = client.jobs_read_for_ack(ReadStreamRequest {
    target: node.clone(), view: Stream::Stdout, offset: 0.into(), limit: 4096,
}).await?;
let through = page.offset.get() + page.text.len() as u64;

// Process the page and save the offset and ACK key in your application first.
let receipt = client.jobs_ack(ack_key.clone(), AckNodeRequest {
    node, boundary: AckBoundary::Through { stream: Stream::Stdout, through: through.into() },
}).await?;
```

After losing a page reply, read the same offset again while the output is retained. After losing an ACK reply, call `operations.get` with the saved key. Attached Rust and MCP share a consumer when the Store and its restore generation, the authenticated user and principal, and the Agent origin match. A new connection with that identity can resume its credit. The native producer and other output owners keep their own acknowledgements.

`AckBoundary::Finish {}` explicitly discards any unread remainder of **this consumer’s enrolled streams on a terminal node**. Use a separate key for that decision. In an applied receipt, `changed` reports whether the acknowledgement advanced and `released` reports whether the selected output was physically released. Other owners can keep it retained. If native cleanup fails after the acknowledgement advances, the receipt records that advance with `released: false`. A rejected claim can return `failed`; an interrupted claim can stay `unknown` and its key prevents a second dispatch.

## Prepare two native revisions from one installation

Include both exact bindings in the inventory passed to `FrozenComponents::from_resolved`
(or `from_snapshot`). In its callback, resolve each revision against its own key.
For example, call `resolver.loop_strategy(&serial_ref, &serial_key)?` and
`resolver.loop_strategy(&parallel_ref, &parallel_key)?` for two revisions of the
same Strategy. Use `installed.prepare(draft)?` for either candidate; each draft
must declare just one pin for that logical Strategy. There is no default or
latest-revision lookup. Preparation does not change a running Agent.

With `aw-host` features `service,harness`, the installation itself implements
`HarnessResolver`: pass `Arc::new(installed)` to the driver's resolver slot.
An absent pin returns `Unavailable`, not another revision. Activation still
rechecks the authorized candidate and binding before installation.

## Bound a request without changing its grants

A trusted embedding can pass `origin.for_request(&stop, deadline, &charge)` instead of `&origin` to a Service facet. Supply the original cancellation token, absolute Tokio deadline and shared admission callback. The Service charges once per public call, not once per Store read or observation wake. `Control::with_request_limits` binds the same window to an attached/MCP endpoint. Neither a wire parameter nor a reconnect renews that window. An expired watch detaches; it does not cancel the Agent. Once a mutation enters its owner, inspect its factual receipt rather than treating a timeout as permission to retry.

## Use the same operation from Rust, MCP or a model

Discover the capabilities of the bound host with `system.describe`. `aw mcp attach` defaults to `inspect`. Standalone `aw mcp serve` requires an explicit profile with `--agent-ref`; otherwise it defaults to `work`. For standalone serving, select `--mcp-profile harness` to add harness authoring, or `--mcp-profile authoring` for every available Control operation. The attached SDK sends typed Control calls. MCP uses flat arguments and the `aw_` prefix. A local durable Agent exposes the following additional model tools only when selected by its host. The same Store, caller and Agent authorize each operation.

| Intent | Attached Rust client | MCP | Model |
|---|---|---|---|
| Prepare a definition or derive an immutable revision | `harnesses_prepare(key, spec)` | `aw_harnesses_prepare` | `harness({definition})` or `harness({from, changes})` |
| Rediscover private candidate refs | `harnesses_list(ListHarnessesRequest)` | `aw_harnesses_list` | `harnesses_list({limit})` |
| Read an exact candidate | `candidate.get(&mut client)` or `harnesses_get(&revision)` | `aw_harnesses_get` | `harnesses_get({revision})` |
| Compare two candidate revisions | `harnesses_diff(DiffHarnessRequest { before, after })` | `aw_harnesses_diff` | `harnesses_diff({before, after})` |
| Create work with an initial selection | `create(key, AgentSpec::new(title).harness(revision))` | `aw_agents_create` | `agent({task, harness_revision})` with subagents and harness selection enabled |
| Recover a prior keyed write | `operation(&key)` | `aw_operations_get` | `operations_get({operation_key})` |
| Page the bound Agent’s Turn refs | `jobs_list_turns(ListTurnsRequest::new(origin, limit))` | `aw_jobs_list({scope: "turns", ref, cursor?, limit})` | `jobs_list({scope: "turns", ref, cursor?, limit})` under its model tool grant |
| List a Turn’s direct finite Jobs | `jobs_list(ListChildrenRequest { turn, cursor, limit })` | `aw_jobs_list({ref, cursor?, limit})` | `jobs_list({ref, scope: "children", limit})` |
| Read current Agent, Turn, durable source or finite Job state | `jobs_get(target)` | `aw_jobs_get` | `jobs_get({ref})` |
| Wait for visible snapshot data to change | `jobs_get(GetJobRequest { target, after, wait_ms })` | `aw_jobs_get({ref, after, wait_ms})` | Agent, Turn or durable source: `jobs_get({ref, after, wait_ms})`. `jobs_get({ref, rev, wait_ms})` compares an Agent, Turn, Process or Graph owner revision instead. For finite Jobs omit `rev` to wait for settlement. |
| Read retained Process or Graph-node output | `jobs_read(ReadStreamRequest { target, view, offset, limit })` | `aw_jobs_read({ref, view, offset, limit})` | `jobs_read({ref, view, offset, limit})` |
| Deliver an exact node page for later ACK | `jobs_read_for_ack(request)` | `aw_jobs_read({ref, view, offset, limit, for_ack: true})` | `jobs_read({ref, view, offset, limit})` credits the native consumer |
| Acknowledge a delivered prefix or finish a terminal node | `jobs_ack(key, AckNodeRequest { node, boundary })` | `aw_jobs_ack({ref, boundary, operation_key})` | `jobs_ack({ref, view, offset})` for Through, `jobs_ack({ref})` for Finish |
| Write text or EOF to a Process or interactive Graph node | `jobs_send(key, SendJobRequest::Process { target, input, rev })` | `aw_jobs_send({mode: "process", ref, input, operation_key})` | Process root only: `jobs_send({ref, input: {text}})` or `jobs_send({ref, input: {eof: true}})` |
| Cancel an exact Turn, a durable source, or a listed Process or Graph | `jobs_cancel(key, request)` | `aw_jobs_cancel` | `jobs_cancel({ref})` |
| Read subsequent Event facts | `events_read(request)` | `aw_events_read` | `events_read({subject, after, limit, wait_ms})` |
| Arrange future delivery | `events_subscribe(key, request)` | `aw_events_subscribe` | `events_subscribe({subject, enabled, once?})` for the calling Agent |
| Publish a custom Event | `events_publish(key, request)` | `aw_events_publish` | `events_publish({event, data?})` within the current Turn |

For example, use `--subagent-enabled --tools-allow harness,operations_get,jobs_get` to select those three tools and enable the funded child constructor. Add native tools by name to the same exact allowlist when needed. `harness` returns the private immutable revision. Pass it to `agent` to select it for a new child. Optional inspection names are `harnesses_list`, `harnesses_get`, and `harnesses_diff`. A host with an attached activator can also offer `harnesses_activate`. Each grant is independent.

A keyed model Control write may omit `operation_key`. The host derives it from the journaled invocation and includes it in the reply. An application that must recover after losing the whole reply should supply and retain its own stable key. A receipt establishes the original write's outcome. A Turn ref lets the caller inspect the resulting execution. Reuse the snapshot’s `version` as the next `after` to compare current state. Event reads take an immutable checkpoint. Start with `after: "now"` for future markers or `after: "earliest"` for retained history. Both return an empty page and a concrete `next` checkpoint. Persist that starting checkpoint before processing. For each subsequent page, commit its effects and `next` together. Reuse the last committed checkpoint after a disconnect. Reads recheck current visibility. A stale or expired checkpoint requires an explicit new baseline and reconciliation.

Finite Process and Graph roots publish `result` and `settled` Events. Use `events_subscribe` for future delivery from another source. For a previously listed Process or Graph, its `provenance.job` identifies the canonical issuing Turn and Job for an Event subject. For the calling Agent’s own fast background work, request its existing constructor `wake` when creating the job. The owner installs that continuation before the job can finish. A subscription opened after creation can miss an earlier completion. For an already issued ref, use `jobs_get` to inspect current state. The public model Jobs controls are `jobs_list`, `jobs_get`, `jobs_read`, `jobs_send`, `jobs_ack` and `jobs_cancel`.

The Rust shortcut `client.agent(&reference)` binds a ref without I/O. Its `get()`, `send(text, key)`, `harness()` and `use_harness(revision, expected_binding, key)` delegate to the same typed methods. Read the current binding before requesting activation. A conflict requires an explicit new decision. The Turn snapshot carries its immutable `admitted_harness`. The Agent snapshot carries `selected_harness`. Each reports `bound`, `unbound` or `unavailable` under current authority. An Agent snapshot also carries its execution state, branch queue depth, and current Turn coordinate when the caller can inspect the original Session queue. A Turn can have `activity.state == "waiting"` before admission. In that case `job.observation` is still null.

For a complete attached Rust call, `client.agent(&target).run(text, &key, RunWait::default())` sends once and follows the original Input through `operations.get`. A settled receipt identifies the exact Turn. `jobs.get` checks current authority before returning its observation. A positive read budget checks that the attachment can observe the target Turn before submitting. The returned `AgentRun` carries the submission, any observed Turn and its admission-time harness selection. A zero read budget returns the submission alone. After a disconnect, use `resume_run(&operation_ref, wait)` against the same origin and target. Retain both references and the key before submitting. The [client guide](../../crates/aw-client/README.md#submit-once-and-follow-the-original-turn) covers the read budget and partial outcomes.

### Migrating older model Tools

The opt-in `aw::model_management`, `model_effects`, `model_agent_control`
and `model_process_control` installers are no longer shipped. Do not map
old grants onto new names.

- Send the [current filesystem argument objects](TOOLS.md#filesystem-conventions)
  for both direct tools and Graph nodes. Old request shapes fail validation.
  For new command lines and `ToolMode::from_str`, use `rw` or `full`; do not
  pass persisted mode labels as fresh grants.
- Hosts use `agent.admission` Hold/Open for new admission control. Fresh
  legacy pauses are no longer written. A retained legacy pause still needs
  explicit release by its original owner; Open does not release it.
- Use `jobs_send` with `input: {eof: true}` to close stdin and `jobs_cancel` to
  request cancellation. These do not create legacy Process intents. Inspect
  retained uncertain receipts with the original owner; do not replay the I/O.
- Use host `agent.inputs` for staged edits. `jobs_send` is submission, not
  legacy `queue_update` or `queue_delete`. Retained Queue facts still own
  exact Input and encrypted payload custody through restart.
- Observe via `jobs_list`, `jobs_get`, `jobs_read`; request delivery with
  `events_subscribe`. A positive `jobs_read` offset is normal. Check for
  gaps or repeated bytes against the returned raw end, not encoded length.
  A tail read does not prove delivery of the prefix. Reading never ACKs.
  `jobs_ack` with an offset requires contiguous delivery to this owner.
  Omitting the offset requests Finish: it can discard unread terminal
  output. Use it only when you no longer need the remaining bytes.
- For a missed wake, [recover the original EventInput](#recover-native-event-delivery)
  rather than replaying the Job or publishing another Event.
- Use host `agent.inputs` operations for staged text, edits, deletion and
  explicit steer/interrupt. Use the plan's `inputs_rev` as `rev`, not the
  Agent revision. Only a blind append on the native or stdio plan API
  can omit it. A hold stops future Turns but permits draft changes.
  Closing freezes the plan, even for a follow-up already bound to a
  live owner. A hold neither releases an older pause nor cancels a Turn.
- Replace `actor_owner::Service::jobs_steer_text` and `jobs_interrupt_text`
  with host `Inputs::add_keyed` and `send_keyed` for the exact active Turn.
  A `jobs_send` grant is not control authority. For a single selected
  control, the owner can inspect the Send receipt’s `control_fact` with
  its original intent and Turn. Acceptance is not application. Never
  redirect an unresolved control to a later Turn.
- Withdrawing View blocks publication and receipt reads. The original
  owner can still record a rejected or uncertain staged control against
  its exact preparation. Restoring View permits inspection, not replay
  of an uncertain Send.
- Model `jobs_send` takes `input: {text}` for a new Agent submission
  (default ref `.`) or interactive Process stdin. Only a Process root
  takes `input: {eof: true}`. Process input needs the independent
  `process.input` grant. Optional `rev` compares before admission.
  A confirmed Process write or EOF returns the revision reserved for that
  input, even if the Job settles before the reply is read.
  No `mode`, Turn, Graph or Node writes. A submission is not a Turn
  start or a queue position. The host chooses scheduling.
- Attached Control's typed Agent queue and Process requests, including
  exact interactive nodes, are separate. Use `jobs_cancel` for supported
  exact targets. Neither operation grants arbitrary OS signals.

### Recover native Event delivery

On [reopening a v81 Store](#open-a-local-sqlite-store), the owner can
rebuild the Event index from the commit log. An authorized driver resumes
scanning from the subscription's own position, not an `events_read` checkpoint.

- New Agent and Turn subscriptions start at the current Event tail.
  Enabling an active rule with unchanged placement and `once` preserves
  its generation, scan position and any wake grant. Changing `once` or
  re-enabling a disabled or lagged rule starts a new generation at the
  current tail under current authority.
- The Store accepts one immutable EventInput and charges the causal budget
  once per recipient, Event ID, subscription subject and generation. A
  one-shot is fulfilled at acceptance, not when a Turn starts. Even after
  rearming, `SessionStore::event_wake_rules` can return the fulfilled
  generation. Recover only its original unbound Input under its own grant.
- Each [live reconciliation](#event-mutations-after-a-writer-transfer)
  scans only up to the tail observed on entry and visits each eligible
  Input at most once. The driver rechecks its registration and grant before
  each scan and Queue projection. The Store checks the recipient's original
  writer epoch, source access and audience in the same snapshot as the Inputs.
- Pass the `EventReadyInput` to `actor_owner::Service::admit_ready_event_input`.
  Fresh Queue admission and claim require that Agent's unbound EventInput,
  exact sender and original payload. Repeating the projection returns the
  existing Queue fact. A later pass can signal a Pending ID again; the
  signal is not an ACK. A Pending wake can be discarded, not edited.
  [Closing the recipient](#close-an-agent-with-waiting-source-jobs) disables
  delivery without deleting accepted Inputs.
- Adding a viewer checks disclosure even before a Turn starts. Readers need
  current View on each source Agent. Sharing beyond a source's audience
  requires Share there, not just Manage on the recipient. A queued Input
  joins a fork's history only through a committed prompt in its ancestry.

## Wait for a source

A source registration returns a Job ref. Keep the operation key until you have recorded the ref. Use `operations.get` to recover a lost registration, `jobs.get` to inspect the Job, and `jobs.cancel` to cancel it. Terminal source Jobs publish `result` and `settled`. Read Events from a saved checkpoint for an index. Use a one-shot subscription for delivery to an Agent.

| What you need to wait for | Raw Control | Model | Attached Rust client / MCP |
|---|---|---|---|
| A UTC deadline | `alarm` | `alarm({at: "1893456000000", wake: true})` | `alarm` / `aw_alarm` |
| A regular file under the Agent’s scoped root | `fs.watch` | `fs_watch({path: "artifacts/out", until: "present", wake: true})` | `fs_watch` / `aw_fs_watch` |
| Changes in an existing directory | `fs.watch` | `fs_watch({path:"src", on:["create","modify","remove","rename"], recursive:true})` | `fs_watch` / `aw_fs_watch` |
| An Event a producer already publishes | `events.subscribe` | `events_subscribe({subject, once: true})` | `events_subscribe` / `aw_events_subscribe` |

The SDK and MCP constructors take an existing parent `turn` and an operation key. The host binds the principal and issuing Turn for model calls. Both constructors are opt-in model tools. With `wake: true`, an attached Agent with wake authority installs a one-shot delivery in the registration transaction, before the condition can settle. A foreground client can use `wake: false` (the default) and observe through Jobs or Events. The standing file watch’s `stream` field identifies its Event history. Buffered process output uses the separate `jobs_read` and `jobs_ack` tools.

**Alarms.** On a local durable host with a clock driver, `--tools-mode off --tools-allow alarm,jobs_get` gives the model the constructor and status lookup. The Queue driver can settle an alarm during an active Turn. A foreground stdio owner can settle one while waiting for its next request. Reattachment reconciles overdue alarms.

On a running Linux owner, `--server-control --server-control-register-alarm` lets a Rust client or selected MCP Work connection register an alarm on an existing Turn with `wake: false`. Save the registration key and issuing Agent before submitting. Recover the original Job ref via `operations.get`. With `--server-control-alarms`, read that ref through `jobs.get`, then pass the returned version as `after` to wait for the clock. MCP selects registration with `--mcp-register-alarm` and status with `--mcp-alarm KEY`. To cancel the selected alarm, the owner enables `jobs.cancel` in `--server-control-writes` and an MCP Work attachment selects it in `--mcp-writes`. Use the issued ref and a separate cancellation key. After reply loss, recover that receipt via `operations.get` and observe `cancelled` or `completed` through `jobs.get`. The original clock and Store handle this independently of model tool selection and inference. [Runnable Rust consumer](../../examples/sdk-client/README.md#resume-an-alarm-by-its-saved-key)

**Files.** On a local durable Linux host, select `--tools-mode read-only --tools-allow read,fs_watch`. Include `jobs_get` if the model needs to inspect the returned ref. The watcher tests the predicate when armed, including when the file already satisfies it. Supported predicates are `"present"`, `"absent"`, and `{"differs_from":"<lowercase SHA-256>"}`. The digest follows the scoped reader’s UTF-8 and size limits. Reattachment checks current state, so a change that reverses while the host is offline can go unseen. Both file predicates and directory watches require the live native read root to match the Agent’s Store layout at registration and reattachment. Fresh registration checks the issuing Turn and attached writer before probing the path. The driver checks the original Project, access generation and writer before observing files and again when publishing. Directory workers check after waiting for the blocking pool. Archiving the Project blocks new observations, not receipt recovery or cleanup.

**Continuous directory watches.** Select `on` for an ongoing stream. The filter accepts any nonempty set of `create`, `modify`, `remove`, and `rename`. `recursive` defaults to false. Paths in change records are relative to the watched directory. Use `path:"."` to watch the Agent’s scoped root. A recursive watch skips the runtime’s private state directory, including when it lives inside the project, so journal writes cannot produce further file Events. The native driver bounds each watch to 1,024 directories and 65,536 visible entries, with a per-directory listing limit of 16,384. Use `jobs.get` for lifecycle and `jobs.cancel` to end the watch.

The receipt includes `stream.subject` and `stream.after`. The latter is a checkpoint taken during registration. Pass both to `events.read`. Commit the index changes and the response’s `next` in one transaction. A keyed retry or `operations.get` recovers the same starting checkpoint. If an Agent also needs delivery, subscribe to the subject first, then drain from the saved checkpoint. A wake is a prompt to drain; it need not carry file names.

To register a directory watch on a running Linux owner, enable `--server-control --server-control-register-watch` and the native scoped `read` grant. Use `client.fs_watch(key, WatchFileRequest::new(turn, changes))` with an existing Turn of the issuing Agent. MCP Work can call `aw_fs_watch` when it selects `--mcp-register-watch`. This socket accepts the `on` form with `wake` omitted or false. The application can recover its Job and starting checkpoint through `operations.get` using the saved key. [Attached MCP registration](../../crates/aw-mcp/README.md#register-a-directory-watch-with-attached-work)

To replay an existing watch on a running Linux owner, start `aw agent` with `--server-control --server-control-watch-events` and the watch’s original read grant. Attach the Rust client to the saved Agent ref, recover the registration with `operations.get`, and pass the exact `stream.subject` and saved checkpoint to `events_read`. For MCP Inspect, give `aw mcp attach` the same Agent ref and `--mcp-watch "$WATCH_KEY"`. Its `aw_events_read` schema identifies that one subject. [SQLite consumer and reconnect commands](../../examples/sdk-client/README.md#drain-a-directory-watch-into-sqlite)

For watch status, pass the registration’s Job `ref` to `jobs_get`. A later read can supply its opaque `version` as `after`. To retire the watch, enable `--server-control-writes jobs.cancel`, save a separate operation key, then call `jobs_cancel` with the same Job ref. An attached MCP Work client also selects `--mcp-watch "$WATCH_KEY" --mcp-writes jobs.cancel`. Recover a lost cancellation reply through `operations.get` with the cancellation key, observe settlement with `jobs.get`, and drain retained changes from the application’s saved Event checkpoint. [Worked example](../../examples/sdk-client/README.md#observe-and-retire-a-directory-watch)

To deliver future changes to the issuing Agent on the foreground Linux owner, include `events.subscribe` in `--server-control-writes` alongside `--server-control-watch-events`. Call `client.events_subscribe` with a saved key, the exact `stream.subject`, the bound Agent as `recipient_ref`, and `enabled: true`. Set `once: true` to consume one occurrence. The receipt identifies the subscription generation. The owner records the Event ID on the recipient's durable input without file names or an automatic model Turn. Enabling delivery and admitting a pending change both require the issuing Project to remain active. To withdraw, send `enabled: false` with a new key. Recover either update through `operations.get`. The application continues to drain its own checkpoint across withdrawal and reconnect. [Runnable Rust example](../../examples/sdk-client/README.md#deliver-future-changes-to-the-issuing-agent)

For an authorized reader, `EventFact.data` carries one observed change, such as `{"kind":"rename","from":"old.rs","to":"new.rs"}`. A reader needs the original caller, Agent, and matching live read grant for path details. An exact stream read whose details are withheld returns `authorization_unavailable` and preserves its checkpoint. Broad subscriptions deliver occurrence markers. Reattachment and gaps in filesystem coverage produce `{"kind":"rescan_required"}` on that same subject, regardless of the filter. Reconcile current files on that record or an expired history checkpoint. Notifications can coalesce. The stream carries names and change kinds. Read the file under its scoped grant for its current contents. A permanent loss of the source settles the Job as `failed`. A long-lived consumer can observe the Job’s `settled` subject or call `jobs.get` with its last version and a bounded wait. An empty change page only means that the read found no matching occurrences. For a standing watch, `wake: true` requests delivery on settlement. Subscribe to `stream.subject` for change notifications.

For a new Histate index, register the watch first, scan the directory, then replay from the registration checkpoint. Treat changes as candidates to reconcile against current files so that duplicate observations are safe. If the checkpoint expires, capture a new `after:"now"` checkpoint on the same subject before starting the replacement scan. The Store’s logical replay window covers the last seven days and at least the newest 65,536 Events across the Store. The underlying SQLite journal and file-change detail grow with recorded activity. The [durable changes example](../../examples/sdk-client/README.md#drain-a-directory-watch-into-sqlite) demonstrates the application transaction, process restart, and explicit recovery after retention expires.

**Schedules and external runs.** Use the producer’s Event subject. A pipeline schedule defined with `aw schedule define --event-agent <canonical-agent>` returns an `event_subject`. The `aw schedule run-due` driver records a marker for each occurrence, including overlap skips. For a CI run, the integration publishes its own completion Event after verifying the run and attempt.

### Drive a scheduled pipeline

With `pipelines`, keep the exclusive SQLite owner open. Call
`store.schedule_claim_run_due(&actor, at_micros)?` once. For `Some(due)`,
drive `due.run_id()` with `pipeline_next_prepared` and return the one-use
handoff with `store.schedule_finish_run_due(due, result.as_ref().err())?`,
even on failure. Pass the actual error: only a [verified pre-intent limit](STATE.md#scheduled-pipeline-handoff)
allows another explicit handoff for this run. Recoverable claims and
independent intervals already due at that limit take precedence.
`at_micros` selects intervals, not the clock for Run expiry. Neither
`schedule_admit_claim` nor `schedule_settle_occurrence` grants a new handoff.

### Close an Agent with waiting source Jobs

- The first authorized close cancels this Agent’s waiting alarms, file
  predicates and directory watches. The Store disables its subscriptions
  and commits each Job’s `result` and `settled` markers with the lifecycle
  change under the original causal budget. A publication failure rolls
  back the change. Completed Jobs and sibling Agents keep their outcomes.
- Cancellation ends the logical wait. It does not mean the deadline passed,
  the file changed or a native worker stopped. It creates no separate
  `jobs.cancel` receipt. Recover the issued ref with the registration key
  under current disclosure. Reading file details still needs the original
  binding and live grant.
- Previously accepted EventInputs remain recorded. A retired recipient
  cannot resume delivery from a fulfilled one-shot. Restart can interrupt
  a delegation and fence delivery without authority to cancel its waits.
  The authorized terminal owner settles them before publishing `closed`.
- A custom `SourceRuntime` must use the supplied Store and trusted
  `CallContext`. Match the attached writer before handoff and carry the
  driver’s epoch into the Store. Persist a selected wake in the fresh
  registration transaction. Reattach to recover a monitor; replaying
  registration does not start one.

## Create a private child on the running owner

Select `agents.create` in the Linux owner's `--server-control-writes`. Persist `client.operation_ref(&key)` before calling `client.agents().create(&key, AgentSpec::new("Reviewer"))`. After a lost reply, attach again to the saved parent origin and call `client.agents().recover_create(&original)`. The applied receipt gives the published Agent ref. A selected MCP Work client uses `aw_agents_create` and reads the same receipt through `aw_operations_get`. This constructor starts an idle worker with an empty history. Child Turn observation and funded delegation require their own grants. [Runnable Rust and MCP example](../../examples/sdk-client/README.md#create-and-recover-a-private-child)

To supply an initial Input, select `--server-control-create-task` on the owner and set `spec.task`. Recover the child and Input through the original creation receipt after a lost reply. A socket offering `--server-control-child-turns` can select the exact Turn as soon as the journal admits that Input. Call `Client::into_control_for_creation(&parent, &key)`, bind the published child, and call `resume_run` with the saved creation operation ref. A running observation has no final answer. For a conditional wait, call `jobs_get` on the selected Turn to obtain a snapshot version, then pass that version as `after` on the same Turn. [Rust attachment](../../crates/aw-client/README.md#create-an-agent-through-its-original-owner) · [MCP attachment](../../crates/aw-mcp/README.md#create-a-private-agent-on-the-running-owner)

For the native `Agents::create` API and stdio `agent_create`, keep the
original caller, origin Agent, request ID and arguments across reconnects.
This also applies without an initial task: a retry returns the current
authorized snapshot of the original Agent, not a second child. A request
ID cannot switch between task and taskless creation. Publication does not
prove a live worker or a completed Turn. Use `create_keyed` for a Control
operation receipt. Older taskless calls that recorded no ID cannot be
recovered this way; inspect the original Agent list before retrying.

### Creation after writer transfer

Bind the origin Actor's original epoch with
`CallContext::with_agent_state_writer_epoch`. Stdio keeps it when
resolving provider settings again. An Actor-backed Control creator
reports the same epoch as its closer via `origin_writer_epoch`.
Do not pass the current Workspace epoch as a substitute.

Fresh creation checks origin View and the bound writer. For an initial
task, both that writer and the independently selected destination writer
must still match after private payload preparation. A stale request
before preparation consumes no key. If preparation already committed,
inspect its original outcome instead of resubmitting with another ID.

- `operations().get` reads a retained fact. An exact `publish_keyed`
  retry can recover the current snapshot without a worker. Both need
  current disclosure. Neither claims the initial Input.
- `create` and `create_keyed` also request activation of an open child.
  An old Actor cannot start it, even after the writer returns to this
  machine. Reconnect under current authority and reuse the original
  identity and arguments. A failure to activate does not undo publication.
- A custom Actor route must implement `AgentActivator::activate_created`
  and recheck the attached **child** epoch just before registering
  its worker. The ordinary `activate` hook is for immediate dispatch.

## Read metadata from a bound Agent

With the Rust Host `service` feature, bind the trusted `CallContext` or
its `ScopedCall`. Binding is free. Each method uses one request admission,
checks origin Agent View and target access in one Store snapshot, then
checks the request window again before returning.

```rust
let reads = service.metadata(&context);
let domains = reads.domain_list(None, 64)?;
let principals = reads.principal_list(None, None, 64)?;
let groups = reads.group_list(None, None, 64)?;
let projects = reads.project_list(None, None, 64)?;
```

- For Principal and group pages, `None` selects the **origin** Domain,
  not a preferred Domain. Pass `Some("/d:DOMAIN")` to select another.
  Project pages use the caller's own namespaces, optionally narrowed
  by `Some(&principal)`. Cursors and limits follow the Store rules below.
- Use `domain_get` and `project_get` with exact canonical refs;
  `principal_get` and `group_get` take `&PrincipalRef`. Only the latter
  returns a roster, with separate owner/admin checks.
- A retained reader holds neither permissions nor a transaction. Losing
  origin View prevents even reads of otherwise accessible targets.
  No model tool, provider, enrollment or execution grant is involved.

### Include optional native Views

Use `domain_with_views`, `principal_with_views` or `project_with_views`
on a bound reader. For example, given a registered Project label and
a Host decision permitting that handle to see this Project:

```rust
use aw_host::service::metadata::TextViews;

let mut views = TextViews::new(&registry, &["cards.label", "cards.other"])?;
views.approve(&label)?;
let result = service.metadata(&context).project_with_views(project_ref, views)?;
let project = result.core;
let label = &result.extensions["cards.label"];
```

- Approve only exact handles for this read. A name alone returns
  `Unknown`, even if registered. A stale or replaced handle returns
  `Unavailable`. The reader resolves one definition snapshot, releases
  the Store before callbacks and never passes a group roster.
- Use synchronous `View` implementations with the exact resource type
  (`DomainSummary`, `DomainPrincipalInfo` or `ProjectSummary`), unit
  query and `String` output. Up to 16 distinct requested names, 16
  approvals and 32 KiB of UTF-8 per result. Invalid include lists fail
  at construction. A panic that unwinds or oversized text gives that
  name `ExecutionFailed`; the core and siblings remain available.
- One request admission. Before each callback and before returning, the
  Host rechecks the request window, origin Agent View and exact target
  access. Revocation withholds the result without refreshing the snapshot.
  Synchronous callbacks must be short; checks do not interrupt them.
  Presentation only, not model context, durable State or Process release.

### Enrich exact Agent and Job reads

Use the same [bounded native Views](#include-optional-native-views).
Approve a handle for **this caller, target and projection**. In
particular, permission to see status does not cover the answer.

```rust
use aw_host::service::TextViews;

let mut views = TextViews::new(&registry, &["cards.job"])?;
views.approve(&status_label)?;
let reply = service.jobs()
    .status_snapshot_with_views(&context, &request, views).await?;
let snapshot = reply.core; // original JobSnapshot, including its comparison result
let label = reply.extensions.get("cards.job");
```

- `agents().get_with_views` gives the View the caller's `AgentSnapshot`.
  `agents().inspect_with_views` takes separate `AgentInspection` handles
  for [Input and work summaries](#inspect-staged-inputs-and-work).
  Both hide an active Turn whose source is unreadable. Hidden work
  remains absent, not a zero count. Before each Agent View callback and
  before returning, the Host rechecks origin and target View and the
  authority for any originally visible Turn or work summary. Revocation
  withholds the result; a newer revision does not replace the snapshot.
- `jobs().get_with_views` takes an exact Turn ref. Its core is
  `Option<AgentTurnView>`; a retained Turn can include the public answer.
  The Host rechecks the original origin, Agent and Turn disclosure before
  each callback and before returning, without fetching the answer again.
- `jobs().snapshot_with_views` and `status_snapshot_with_views` pass
  only the authorized `aw_control::JobSnapshotValue`, never the version.
  Before each callback and before returning a snapshot, the Host rechecks
  access to the original fields or the original finite manager. A newer
  state does not replace the captured value. Status never fetches a Turn
  result; full reads can release it. Keep each projection's own version
  for [conditional reads](#discover-the-active-turn).
- No matching Turn or source observation, `Unchanged` or `Stale`:
  the core is intact and `extensions` is empty. Waiting or inherited
  activity alone is not a retained Turn. Denied reads run no Views.
  A wait spends one admission and completes before callbacks. A View
  change doesn't wake it or change the version. To refresh presentation
  alone, read again without `after`.

For one native View with a typed query and output, call
`agents().get_with_view(context, agent_ref, &registry, approved, name, query).await`.
Pass the exact approved handles for this caller and Agent. The View
receives the captured `AgentSnapshot` and needs no codec. A missing
approval returns `Unknown` in `reply.view` without hiding `reply.core`.
The same origin and target checks guard both callback entry and release;
the outer deadline and cancellation also apply while awaiting the View.
`jobs().snapshot_with_view` and `status_snapshot_with_view` take the same
native handle, name and query for `JobSnapshotValue`. They return the
original `JobSnapshot` and one typed result. A missing observation,
`Unchanged` or `Stale` returns `Unavailable` without running the View.

These are Rust Host options, not automatic registration for stdio,
Control or model tools.

### Inspect Checkpoints and Sandboxes

Use the original Agent context. Both reads recheck its View and the
selected resource in one Store snapshot. Neither follows a redirect to
another Project.

```rust
let checkpoints = service.checkpoints();
let page = checkpoints.list(&context, ".", None, 16)?;
if let Some(item) = page.first() {
    let boundary = checkpoints.get(&context, &item.id)?;
    println!("{}: {:?}", boundary.history_head, boundary.lifecycle);
}

let sandboxes = service.sandboxes();
let page = sandboxes.list(&context, &aw_control::ListSandboxesRequest {
    project: None, cursor: None, limit: 16,
})?;
if let Some(item) = page.items.first() {
    let sandbox = sandboxes.get(&context, &item.sandbox_ref)?;
    println!("{}: {} bindings", sandbox.canonical_ref, sandbox.source_count);
}
```

- Checkpoints require View of the source Agent. Use `.` or an exact
  same-Project Agent ref. Request 1–64 live entries,
  ordered by creation time then ID. On a full page pass the final ID
  as `after` for the same Agent. A retired cursor still works.
  Lists omit retired Checkpoints; exact get can return a tombstone.
  Its empty source list says nothing about the original capture.
- Sandbox reads require independent Project access. An Agent grant
  alone cannot list or inspect its Sandbox. The existing list returns
  counts and `next_cursor` (limit 1–200). Exact get takes a
  `&aw_control::SandboxRef` and includes named bindings and their revisions.
- Both exact reads support `get_with_views(&context, target, views)`.
  Approve [bounded text Views](#include-optional-native-views) on
  `aw_host::service::CheckpointMetadata` or `SandboxMetadata`, not
  private Store snapshots. Use `get_with_view(...).await` for a single
  approved native handle with a typed query and result, without a wire codec.
  One call spends one admission. The Host rechecks origin and resource
  disclosure before each callback and before returning, without reloading
  source metadata. If a Checkpoint retires during presentation, a fresh
  read can return its tombstone.
- The Checkpoint exposes its history boundary and note, not its creator.
  Source descriptions include public kind, access, policy and compatibility.
  Extension kinds say `extension`. Neither read exposes private paths,
  extension driver IDs, source refs or retained versions. A separate
  [stdio approval](CLI.md#read-approved-source-identities) does not pass
  through to native Views. No physical verification or materialization.

### Create or retire a Checkpoint and close a Sandbox

Only expose these methods on an explicitly authorized Host port.
Use the authenticated envelope's stable, namespaced ID (up to 256 bytes)
for each operation. Bind the original Actor writer epoch, never a value
from request parameters.

```rust
use aw_host::service::SourceCoverage;

let bound = context.with_agent_state_writer_epoch(original_actor_epoch);
let checkpoints = service.checkpoints();
let saved = checkpoints.create_history_keyed(
    &bound, create_id, ".", SourceCoverage::None, Some("before review"),
)?;
```

- Creation needs View of the source Agent. `None` seals the latest
  committed history, not an unresolved Turn. `AutoAllRequired` on a
  fresh request requires an open binding with no required sources.
  No fallback, selected capture or materialization. Retry with the same
  literal selector, coverage and note. On an exact retry, `.` still
  names the original result, even if a different Agent is now current.
- `checkpoints.delete_keyed(&bound, delete_id, &saved.id)?` requires
  current Manage on the source Agent and a live Project. Project creation
  and Domain administration do not confer this permission. It returns
  `CheckpointDeleteOutcome::Retired` for retirement or acknowledgement.
  A Prepared or Unknown restore of that exact checkpoint blocks retirement,
  with or without captured sources. This check reads the original receipt,
  not the driver. Retirement does not rewrite history or release retention.
- `service.sandboxes().close_keyed(&bound, close_id, &sandbox_ref, Some(rev))?`
  takes a canonical `aw_control::SandboxRef` and requires independent
  Project authority and quiescence. Repeat the observed revision or its
  omission exactly. A closed snapshot includes the source count, not
  binding details. Close never removes files.

Every call spends one admission and requires a nonzero epoch. Fresh
requests, including acknowledgements, require the original writer epoch
to be current.
Matching receipts survive writer transfer. Disclosure requires current
View of the bound Agent and the original target authority in the same
Project. Recovery can return a retired Checkpoint or a closed Sandbox
with a later revision. If disclosure is lost, creation can return a
non-retryable denial, deletion `PriorInvocation`, and close `None`.
None of these permits a new request ID for the same work.

### Inspect and withdraw Vault bindings

Use the trusted current Agent. Listing and withdrawal are separate:

```rust
use aw_host::service::{VaultSetOutcome, VaultSetRequest};

let agents = service.agents();
let items = agents.vault_list(&context, authorize_metadata)?;
let bound = context.with_agent_state_writer_epoch(original_actor_epoch);
let request = VaultSetRequest {
    reference: ".".into(),
    name: binding_name,
    binding: None,
    rev: observed_agent_rev,
};
let outcome: VaultSetOutcome = agents.vault_maintain_keyed(&bound, request_id, &request)?;
```

- Listing requires current Manage **and** independent Host approval.
  `authorize_metadata(caller, exact_agent_ref)` returns a live guard for
  the complete binding list. Acquire it before the Store read, without
  disclosing data or performing effects. Cleanup runs after the Store
  unlocks. A cancelled read can withhold the result.
- At most 128 `VaultGrantSummary` rows, ordered by name: `name`,
  `projection`, `grant_rev` and `status`. Neither `Stale` nor
  `RevalidationRequired` authorizes use. No provider or entry identity,
  private policy, backend locator or secret.
- Bind the original trusted Actor writer epoch, never a request field.
  Fresh withdrawal requires exclusive Store ownership, current Manage,
  that writer and the observed **Agent** revision, not `grant_rev`.
  Removal advances the revision once; an absent binding records a no-op.
  Cleanup works while held, closing or closed. A non-null binding can
  only recover a prior receipt.
- Keep the original authenticated request ID and every field, including
  the literal `.` or exact current Agent ref. The [stdio maintenance
  port](CLI.md#maintain-vault-bindings-without-a-provider) uses
  `rpc:stdio:vault-set:{request_id}`. A matching retry after writer
  turnover can return `VaultSetOutcome::Applied { rev }` with the original
  revision. It does not remove a later grant. A different bound Agent or
  lost Manage can yield `VaultSetOutcome::PriorInvocation`. Neither
  outcome authorizes a new attempt or describes the current bindings.

## Inspect Domains and Projects

Use `store.domain_list(&caller, after, limit)?` and
`store.domain_get(&caller, "/d:DOMAIN")?` for active memberships.
`store.project_get(&caller, project_ref)?` returns the same summary as
`project_list`. To narrow discovery, pass your own `PrincipalRef` to
`store.project_list_for(&caller, Some(&principal), after, limit)?`.
Another user's ref, a group or a cursor from a different Domain cannot
select that scope. Agent View doesn't grant Project access.

The [offline CLI](CLI.md#inspect-domains-and-projects) uses these same
Store snapshots. Start with `None`, then pass `Some(&last.canonical_ref)`
in the same scope. Page sizes are 1–256. Each read checks current access,
including the anchor. Names don't affect ordering. The administrative
`domains` and `domain` methods can provision defaults; don't use them
as metadata readers.

## Inspect Principals and groups

On an open Store, supply an exact Domain ID and a page size of 1–256:

- `store.principal_list(&caller, domain, after, limit)?` lists active
  metadata in (kind, handle) order. `principal_get(&caller, &reference)`
  returns the same metadata, not a roster.
- `store.group_list(&caller, domain, after, limit)?` returns manageable
  group summaries in handle order. `group_get(&caller, &reference)`
  returns the revision and roster. Use `member_refs()` for canonical refs.
  Both require current group ownership or Domain admin authority in
  addition to active Domain membership.

Use `None`, then `Some(&last_ref)` with an `aw_control::PrincipalRef`.
Each page is a new read snapshot: it rechecks the caller and anchor.
A rename cannot reorder results. These [offline reads](CLI.md#inspect-principals-and-groups)
never resolve a missing ID as a name or provision a default Domain.
The original one-shot selector APIs retain their separate lookup rules.

## Change a group by Principal ref

Use `aw_host::service::GroupChange` with the authenticated request ID:

- `service.change_group_keyed(context, request_id, change)?` admits one
  request. A fresh change checks origin Agent View and the bound writer
  epoch when supplied. The origin need not be in the target Domain.
- `store.group_change_keyed(&caller, None, request_id, change)?` is the
  unbound local form. The [CLI](CLI.md#manage-local-groups) prefixes
  IDs with `cli:group:`. Neither form starts a runtime or enrolls users.

Fresh changes require active membership, local Domain authority and any
required quorum. Use the exact Domain ID for `Create { domain, name, members }`
as Domain owner/admin. Use a group `PrincipalRef` and its observed revision
for `Edit { reference, rev, name, members }` or `Delete { reference, rev }`
as group owner or Domain admin. Supply at least one edit. `Some(&[])`
clears membership; `None` leaves it alone. Supply at most 512 existing
active same-Domain user refs before deduplication. Group grants follow
the [current set](#observe-a-group-membership-change), not an Agent revision.
Agent View and inherited Turn disclosure still require a live user Principal
in the granting Domain. Neither grants access to a Project's private harness.

Deletion tombstones the handle. Current ownership, ACLs, namespace use
and a retained Agent's selected HistoryGrant block it. Dropping a direct
ACL need not retire that grant. Unselected historical grants do not block
deletion. Projects, Sandbox execution grants and Vault grants currently
bind users, not groups.

## Recover a group after a lost reply

Keep the original Store, stable caller, origin, operation, ID and arguments,
including the original revision. Member order and duplicates don't matter.
Changing the semantics conflicts. Even a no-op edit binds its ID. Matching
retries read the original commit fact before writer, quorum or member
resolution. They never reapply a change.

- `Some(GroupRevision { reference, rev })` names the committed result,
  even after later edits or deletion. It is not a roster or a current
  fence. [Read the group again](#inspect-principals-and-groups) before
  another change.
- `None` acknowledges a committed change without disclosing it. Check
  current Domain membership, bound origin View and, for edits or deletion,
  management authority. A replacement can itself withdraw origin View.
- The original `SessionStore::group_create_host` shares the unbound create
  identity and returns only the optional ref. Unlike the strict API it
  can register known users. The unkeyed `create_principal_group` adapter
  can bootstrap a first Domain without a selector on an empty Store.
  Neither restores revoked membership.

## Observe a group membership change

Use `EventSubject::from_resource_ref(group_ref, "changed")` with the
[normal page checkpoint](#observe-agent-changes). The native Store
returns `{"aspect":"members","rev":N}` once per changed member set.
`rev` is the group revision. A rename can advance it without a membership
Event. Group edits never publish a change on each referencing Agent.

An exact read requires current Domain metadata access on the group's
authority Store. Group membership or Agent View alone is insufficient.
A revoked reader privately skips unread rows. A visible authority move
makes the old checkpoint stale. Neither editor identity nor the roster
is returned. Use [`group_get`](#inspect-principals-and-groups) with separate roster authority.

Control returns the Event marker, not this native data. The exact selector
can feed an explicitly activated [Handler](#poll-and-acknowledge-an-attached-handler)
or [a durable subscription](#subscribe-an-agent-to-metadata-changes).
Principal wildcards are not supported.

## Observe Sandbox changes

Build the exact selector with
`EventSubject::from_resource_ref(sandbox_ref, "changed")`.
Use the [normal page checkpoint](#observe-agent-changes). Establish
the baseline **before** reading the [Sandbox](#inspect-checkpoints-and-sandboxes)
so a concurrent edit remains observable.

- The native Store returns `{"aspect":"sources","rev":N}` for a binding
  change, a settled AW-owned write-capable effect, or the release of
  retained bindings after close. Closing emits
  `{"aspect":"lifecycle","rev":N}`. These are Sandbox revisions, not
  `event_rev`, binding revisions or proof of a particular file edit.
- No Event for initial layout, grants, rejected or unchanged requests,
  Prepared/Unknown custody, no-start, or replay. A later proven change
  publishes once, subject to the normal causal hop limit. Reread
  current state. The hint names no binding, driver, path, editor or
  private receipt. It does not advance any sharing Agent's `rev`.
- Reads require the Sandbox's current Project authority, a locally hosted
  Workspace and local Domain authority. Agent access and execution grants
  cannot substitute. Revoked access skips unread rows privately; a visible
  move off this Store makes the checkpoint stale.
- `service.events().read` also checks origin View and the bound Project.
  It returns markers only. Keep its checkpoint separate from unbound
  Store reads. An explicitly activated Handler or durable subscription
  can use the exact selector, not a wildcard.

## Subscribe an Agent to metadata changes

Use the exact `changed` subject as `subject` in `events_subscribe`, with
`enabled: true`, a saved operation key, and your bound Agent as `recipient_ref`.
Set `once: true` to accept at most one future change. This uses the existing
subscription generation, EventInput and wake authority. It does not attach
an Agent or grant the subscription permission to start a Turn.

The creator and every recipient viewer must independently be able to
read that exact Group or Sandbox on this Store. A group ACL is not a
proof for its changing membership; an Agent Share grant cannot replace
metadata authority. The owner rechecks access before accepting an Input
and recovering its wake. Accepted Inputs retain the actual Group or
Sandbox ref and the redacted hint, not the editor, roster or source details.
A later ACL expansion or history share must respect the retained source.

Use `service.events().list_subscriptions(call, &recipient, after, limit)`
for active or lagged rules (1–256 per page). Pass `None` to start, then the
last returned subject as `after`. Origin View and recipient Control or
Manage are checked together on each page. A disabled rule is no longer a
valid cursor; scan and baseline positions stay private. No runtime is needed.

## Observe Agent changes

Use `EventSubject::from_resource_ref(agent_ref, "changed")` and save
the `next` checkpoint from `events_read_page` with `EventReadAfter::Now`.
Resume with `EventReadAfter::Checkpoint(next)`. Each read checks current
View. The Event is a hint to reread state, not a grant or a receipt.

- A direct ACL change emits `{"aspect":"access"}`. Read the current ACL
  and use Agent `rev` for edits. Group membership changes do not publish
  on referencing Agents.
- A draft batch or staged Send emits one `{"aspect":"inputs","inputs_rev":N}`.
  Use `inputs_rev` for the plan. Drafts leave Agent `rev` alone; Send also
  advances it when custody transfers.
- Changing admission emits `{"aspect":"admission"}`. Holding pauses
  future Turns; it does not cancel a running Turn or discard Inputs.
- Entering `closing` or `closed` emits `{"aspect":"lifecycle"}` once
  per transition. The hold imposed by close emits no separate Event.
  Reread the Agent: only `closed` is terminal. If a delegated Job also settles,
  `settled` and `changed` have different IDs at the same Event revision.
  A parent Tool's close carries its causal scope, not a Turn number
  on the child. Owner restart can interrupt a delegated Agent without
  a caller; the Event then has no actor. It does not prove that an
  uncertain effect succeeded.
- A title edit emits `{"aspect":"title"}`. Event data carries no title,
  ACL entries or draft text. `event_rev` orders the source's Events; it
  is not a mutation revision. Receipt replay emits nothing.

## Retry an Agent state change

For `agent_edit`, `agent_admission` and `agent_access_set` on stock
stdio, retain the request ID, origin Agent and literal arguments.
In Rust, use `service.agents().change_keyed(context, id, reference, change)`
with `aw_host::service::AgentStateChange`. Each operation binds its ID
for the authenticated caller, including when nothing changed. Do not
switch between `.` and an explicit ref or add a revision on retry.

An Actor-backed host binds `CallContext::with_agent_state_writer_epoch`
to the origin Actor's original epoch. Supply the same immutable value via
`AgentCloseRuntime::origin_writer_epoch` and check it through terminal
settlement. Stock stdio and its attached Control do this for edits,
admission, access changes and close. After writer transfer, reconnect for
fresh changes even if the writer returns and Agent `rev` is unchanged.
A target in another Project still needs its own writer and permissions.

A replay returns the current authorized snapshot, not the old requested
state. A lost hold cannot undo a later open. If access has been withdrawn,
`None` (stdio `prior_invocation`) acknowledges the change without details.
This is not a Control operation key. Unkeyed native methods and Control
CAS requests have no replay receipt. If an unkeyed ACL edit removes your
own View, the edit commits but the returned snapshot is denied. Reread
before making another change.

For stock stdio `agent_close` or Rust `Agents::close_keyed`, keep the
same ID, origin, literal target and optional revision. The receipt records
**admission**, not cancellation or settlement. A retry can report
`closing` without contacting the controller, even if the first call lost
its reply or failed after admission. Inspect the original owner and
outstanding work before asking it to finish. Only `closed` is terminal.
A Rust runtime must opt in via `AgentCloseRuntime::supports_keyed_close`
for the same Store. Existing unkeyed ports provide no replay guarantee.

### Finish an Agent close

- A fresh routed close pins the target writer and Control generation
  across controller selection. The stock router holds the original
  registration. A retired driver cannot redirect the signal to its
  replacement. Mutable Rust routers must implement
  `AgentCloseRuntime::select_close_controller` with the same guarantee.
- The live owner retires only `Pending` Queue entries on this branch.
  An accepted EventInput remains a fact. A claim, acceptance or
  unresolved Control still needs its original disposition. If the
  mailbox withdrew an accepted Input before dispatch, verify the exact
  `Rejected` fact and explicitly inspect that Queue entry. This is not
  a settled Turn. Never repeat the Input or signal to recover a reply.
- The live owner must settle the Turn, Hook custody and directly owned
  finite work. `agent_finish_close` checks the durable Run, hazards,
  Actor Input and Control receipts, finite exposures and journaled
  source releases in the terminal transaction. Two published finite
  generations with the same canonical ref cannot share one settlement
  Event as proof. A missing Process is not evidence that it stopped.
- A live delegation settles the child, allocation and lifecycle together.
  After owner loss, `interrupted` ends the delegation attempt, not the
  Agent. Recovery holds the Agent at `closing` and disables subscriptions.
  Reopening the Store again is not proof of quiescence.

### Stage Inputs without a runtime

`Service::drafts()` exposes the read and draft methods of `Inputs`,
without a Send route. Given a trusted context, a fresh Host operation
key and an approved batch of `AgentInputAdd` values:

```rust
let drafts = service.drafts();
let plan = drafts.plan(&context, target)?;
let receipt = drafts.add_keyed(&context, key, target, &items, plan.revision)?;
```

- `plan` returns ordered IDs and intents without opening the vault.
  `read` returns one UTF-8 window at the observed plan revision
  (4–16,384 byte limit). `list` decrypts the full plan, including
  creator and last editor. All require current origin and target View.
- `add_keyed`, `edit_keyed` (including reorder) and `delete_keyed` use
  the same caller/origin/key namespace and compact receipts as Control.
  The [offline CLI](CLI.md#edit-staged-agent-inputs) uses the exact Agent
  as both origin and target. To recover, keep the original arguments,
  including revision. A matching reply describes the original operation
  even if those IDs have since been deleted. It is not a new edit fence.
- Fresh keyed changes require the target writer and plan revision.
  Full-plan `add` also allows blind append, not blind insertion.
  Bind an Actor's original epoch via `with_agent_state_writer_epoch`,
  as stock stdio does. This additionally fences the origin, not a
  different target's writer. A stale epoch blocks fresh changes, not
  currently authorized reads or receipt recovery.
- A draft mutation advances `inputs_rev` once and emits one `changed`
  Event with `aspect: "inputs"`. Agent `rev` stays unchanged. Drafting
  is not Submit. For staged Send use `service.inputs(runtime)` with
  the original live owner.

### Staged Input retries

For full-plan `Inputs` calls and stock stdio `agent_inputs_*`, retain the
same caller, origin, ID, literal target (`.` is distinct from an explicit
Agent ref), selection and plan revision. Both origin and target need
current View. A retry reads the current plan. An older unbound receipt
cannot prove the origin or spelling: inspect instead of changing the ID.
Attached Control's keyed methods still return the original compact receipt.

Implement `InputOwner::binding` with `InputOwnerBinding::new`, borrowing
the live owner's Store, principal, Session, branch, site and writer epoch.
Send publishes before rereading unselected drafts. A failed read does not
withdraw an accepted steer. Check the original facts; acceptance is not
delivery or Turn completion.

### Send after a writer transfer

Bind the sender's original Actor epoch with
`CallContext::with_agent_state_writer_epoch`. Stock stdio retains it for
Control and full-plan calls. Do not refresh it from the Store on retry.
For a fresh direct or staged Send, the recipient's Workspace writer is
selected independently, before live lookup. Neither a replacement Actor
nor transfer back to the original node can update an existing preparation.

- Direct Send checks both writers at Queue admission. Paired membership
  still commits with its original Input. An Action also needs its original
  registration and Submit authority.
- Staged Send checks both writers at live binding, encrypted steer
  preparation and atomic publication. If publication fails, inspect the
  original facts. Withdraw a live segment only through its original
  owner while both receipts are still Prepared. Never repeat an uncertain
  handoff or treat a failed plan read as proof of non-acceptance.
- Exact replay under current disclosure needs no live lookup or wake.
  It cannot start a Turn. Explicit child resume separately checks the
  origin writer and the original pending Input at claim.

### Recover a same-Turn steer or interrupt

- Use the exact canonical Turn on the original Session and branch.
  Preparation and acceptance require the running Turn's writer epoch.
  A hold allows same-Turn control; closing blocks both steps. A refused
  target or authority check at preparation does not open the vault.
- The stock `InputOwner::publish_control` commits the Send before the
  Runtime exposes the update to a Step. Custom owners must exclude Steps
  through publication or use `admit_committed_authority_update` with
  only the Store commit in its callback. Never reenter the Runtime there.
  A provisional segment cannot enter the journal as an accepted steer.
- After cancellation or restart, the Session owner can call
  `authority_steer_finalize_turn` with the **current** writer epoch
  once the original Run stops running. It records `Applied` once per
  `Accepted` request matching the original Run epoch, target, journal
  ordinal, boundary ID, fingerprint and participant evidence. No vault
  read, delivery or new grant. Participant retries also require the
  journal to confirm steer versus interrupt.
- A conflict can follow a successful disposition of other requests.
  Inspect each original fact. Missing proof leaves `Accepted` unchanged;
  `Prepared` and `Accepted` independently block terminal close.
  Finalization never changes `Unknown`. Do not resend to another Turn.
  The host-only `authority_steer_payload` read requires the exact current
  `Accepted` receipt, its active writer and the original encrypted vault.

### Cancel an exact Turn after a writer transfer

Use `service.jobs().cancel` with the original canonical Turn ref and
a distinct cancellation key. Bind the caller's original Actor epoch
as for [Send](#send-after-a-writer-transfer). A new cancellation checks
current Control, its generation, any expected Agent revision and both
Workspace writers. Returning to the same node does not restore an old
preparation.

- Direct, Send-bound, child and paired calls use the original Actor's
  active Turn and dispatching Input. A selected submission also binds
  the cancellation to that Input, not a later Turn of the same Agent.
  Foreground prompts require the exact journal and prompt receipt.
- Inspect the original key with `service.operations().get` after a
  lost reply. Current View can recover a terminal receipt without a
  live controller. A durable `Prepared` or `Unknown` is not permission
  to send another signal. Inspection does not retry it.
- `Applied` means the controller accepted the signal. Observe the Turn
  separately for settlement. Cancellation does not close the Agent,
  undo effects or cancel a later Input.

### Inspect a bound Actor receipt

Use canonical Agent refs and `operations().get` for Control submissions.
For the lower Actor receipts of an explicitly bound owner,
`aw::actor_owner::ActorMetadata::query(&operation)?.apply(&owner)?`
selects the same public fields as stdio `actor_query` and MachineLink
`Query`. The transport must authenticate and authorize its own caller.

- Use the original request ID. Branch and recipient site come from the
  owner, not the request. More than 128 visible rows fails the list;
  query an exact ID instead. No Session ID, payload digest, ciphertext
  reference or process incarnation is part of the Input or Control reply.
- `ActorOperationResult` retains trusted native facts in Rust. Serialization
  now emits the public projection only. It no longer implements
  `Deserialize`: a reply cannot reconstruct an admission or grant.
- `ActorMetadata::disposition` requires separate authorization. It cannot
  run live Turn Control or read a private Notice. If the reply is lost
  or withheld, inspect the original fact rather than repeating the change.

## Select a new Agent’s first revision

A native embedding can call `service.harnesses().prepare_native(context, key, definition, &inventory)` to publish and resolve one exact candidate. `prepared()` is local custody only. `portable_receipt()` reports the original publication and current missing pins or readiness; it cannot be used to install code. Attached/MCP `harnesses.prepare` remains a metadata-only operation.

On the running Linux owner, enable `--server-control --server-control-writes harnesses.prepare,agents.create --server-control-create-harness --server-control-create-task`. Check `client.supports_create_harness()` before selecting a candidate. Preparation and creation use separate keys at the same parent. Persist both operation refs before sending their calls.

```rust
let prepare_op = client.operation_ref(&prepare_key);
let create_op = client.operation_ref(&create_key);
// Persist prepare_op and create_op with the workflow.
let candidate = client.harnesses().prepare(&prepare_key, definition).await?;
let mut spec = aw_client::AgentSpec::new("Reviewer").harness(candidate.revision().clone());
spec.task = Some("Review this change".into());
let creation = client.agents().create(&create_key, spec).await?;
```

If you saved a candidate digest but lost its revision ref, enable `--server-control-harness-list`. On an attached MCP Harness connection, call `aw_harnesses_list` with `{"limit":32}` and match the digest in the returned `candidates`. Resume with `{"limit":32,"after":"<next_after>"}` at the same parent until `next_after` is null. Rust accepts the same cursor after reconnect. Each row carries the revision and digest. To recover a particular preparation receipt, call `operations.get` with its original key.

For a review before creation, enable `--server-control-harness-reads`. Read the original and derived definitions, then call `harnesses_diff` with their exact revision refs. The stock example changes the `instructions` and `tools` fields on the same Toolset component. The diff lists both fields and an empty component-change list. Inspect the derived definition and pass its revision to `AgentSpec::harness`. Attached MCP offers the two reads on `--mcp-profile harness`, including with `--mcp-writes none`. [Runnable reviewer](../../examples/sdk-client/README.md#select-a-prepared-harness-for-a-private-child)

On reconnect to the same trusted host, caller and origin, `client.harnesses().recover_prepare(&prepare_op)` and `client.agents().recover_create(&create_op)` each perform one receipt lookup. An applied creation identifies the published child. The recovered handle can bind that child even if the original create response was lost. The stock parent socket accepts the initial Input in `spec.task` and uses the creation key for its receipt. The creation operation’s `initial_input` holds the visible Queue receipt for the task supplied at creation. Once the Input settles, that receipt identifies its exact child Turn. On the bound child, `resume_run(&create_op, wait)` follows the original Input even after later work. If a manager edits the pending Input, the Queue stores a new payload, even for identical text. The creation key still identifies the child and omits the replacement Input.

For a follow-up, enable `agents.send` and `--server-control-child-send` on the parent. Use `Client::into_control_for_child(&parent, &create_key, None)`, select the returned child with `selected_child_agent()`, and send the Input under a fresh key. The send operation ref retains the parent origin. Recover its Queue receipt with `operations.get` under the send key. On a read-capable socket, pass `Some(&send_key)` to the same constructor after settlement. Call `resume_run(&send_op, wait)` on the selected child to recover its exact Turn and admitted harness. [Stock Rust and MCP workflow](../../examples/sdk-client/README.md#send-a-follow-up-to-the-same-child)

MCP `aw_agents_create` uses the same `harness_revision` parameter and original operation key. A task-less create does not drive a Turn. With no explicit revision, the concrete creator uses its configured default (or its legacy fixed configuration), never the current Agent’s active revision. The stock child uses `aw.cli / created-agent / fixed-v1` for its Context, Strategy, Route and Toolset. Set `HarnessDefinition.tools` to choose the names the model may call within that Toolset. Omission inherits the host selection, `[]` declares no tools, and `["read"]` declares only `read` when the child can use it. The host checks its grants and each tool’s availability. The child’s provider, Tool budget and 64-child/depth-8 envelope still apply. [Choose tools from Rust or MCP](../../examples/sdk-client/README.md#choose-the-childs-tools)

To use an external MCP tool on a private child, the owner supplies the endpoint, an explicit `--mcp-allow SERVER:TOOL` grant, and `--server-control-child-mcp CREATE_KEY`. The application selects `mcp__SERVER__TOOL` in the same `tools` list and creates the child under that key. A native embedder can use `aw_mcp::prepare_tools` on its transport runtime and install those handles on the receiving Agent before harness adoption. Keep that runtime running while the handles are in use. [Stock owner example](../../examples/sdk-client/README.md#give-one-child-an-external-mcp-tool)

To offer a registered instruction file to attached authors, start the owner with `--server-control-skill NAME` and the `harnesses.prepare` write. Select it with `changes.append_skill` when deriving a private candidate. The owner copies the registered text into the revision. The application chooses the name, saves the preparation key and selects the resulting revision for its child. A saved revision can be recovered after the file changes or the name is withdrawn. The local path stays with the owner. [Rust and MCP example](../../examples/sdk-client/README.md#select-a-registered-skill-for-one-child)

When updating an existing Rust `HarnessDefinition` struct literal, add `tools: None` to preserve its behavior. The serialized definition then has the same bytes and digest. Pass a `DeriveHarnessRequest` directly to the Rust `prepare` method, or use `HarnessSpec::Derived(Box::new(request))` when constructing the enum explicitly. On MCP, the input schema for `aw_harnesses_prepare` advertises the optional field.

A creator that does not support exact initial selection refuses before publication. Read `operations.get` if the key had already been used. Publication, worker readiness and Turn admission are distinct. If an opted-in worker cannot install the exact candidate, inspect `operations.get` with the same key: the child and an unclaimed initial Input may already exist. Never create another child to compensate for a lost response. The Turn snapshot’s `admitted_harness` identifies the selected revision at admission. [Stock Linux workflow](../../examples/sdk-client/README.md#select-a-prepared-harness-for-a-private-child)

On the running Linux owner, `Client::into_control_for_child_observation(&parent, &create_key)` verifies the private publication. Use `observed_child_agent()` for the target. The existing `agent(&child).harness()` returns its current visible binding, and `jobs_get` or `watch_job` reads the Agent snapshot with activity. Each read uses current authority and can run before the first Input. [Read-only Rust and MCP workflow](../../examples/sdk-client/README.md#observe-a-private-child-agent)

For a replacement, select a created child with `Client::into_control_for_child_harness(&parent, &create_key)`. Take the child ref from `selected_harness_agent()` and call `agent(&child).use_harness(revision, expected_binding, activation_key)`. A separately authorized Turn read gives the historical binding revision. A successful activation receipt gives the new version. Save the activation operation ref at the parent before sending. On reconnect, `operation_receipt(&saved)` recovers it through `operations.get`. Attached MCP uses a Harness connection with the same creation key and an explicit activation write. [Runnable example](../../examples/sdk-client/README.md#change-the-same-child-between-turns)

For an already-bound Agent, `ActivationRequest::next_turn(agent, revision, expected_binding)` builds the existing CAS request. Pass it and the original operation key to the [native activator](../../examples/sdk-host/src/native_harness.rs) or `client.harnesses_activate`. It does not fetch a newer binding, attach experiment evidence or retry. Both `aw_client` and `aw_host` (with `service` or `harness`) export these same request types.

To watch without submitting work, call `client.watch_job(agent_or_turn, max_calls, wait_ms)?` and pull with `next().await?`. The initial snapshot and every comparison each consume one call. A stale cursor is returned once, never silently reset. Exhaustion means stop observing, not that the Turn finished. See the [client guide](../../crates/aw-client/README.md).

### Run a child under the parent’s delegation budget

On the native single-user CLI, use `--subagent-enabled --tools-allow harness` to let the parent model prepare a private revision and pass it to `agent` in `harness_revision`. Use `--subagent-tools off` for a model-only child and `--subagent-max-model-attempts 1` to allow one child provider attempt. The parent’s Tool call owns the allocation. The child’s original journal records its selected revision, account, payer and inference executor.

New allocations, routing attempts and child publication require the original parent Turn’s writer epoch. For a managed Git child, keep the guard returned by `SessionStore::hold_subagent_parent_layout` from before Git discovery through checkout preparation. It pins the layout, not the writer. The Store rechecks the parent’s admission and ambient Sandbox before planning and publication.

The CLI checks the stable child’s router against the original Store and Actor before allocating the child. A managed child’s file tools use that router to pin their own checkout until each worker exits, even if the Turn stops waiting. This does not enable Job controls or shell access.

For a classified child, pass `journal.for_delegation(&root.id, &allocation.id, classifier.identity())` to the routing executor. It reserves one attempt before provider intent and checks the original journal result before counting usage. Saving a route-once preference and consuming the selection both require that accounting and the live parent Turn. A child classifier receipt cannot start an ordinary Chat.

Planning and publication both require a live delegation budget. Planning reserves the checkout and its subdirectories against new Sandbox and Session use. Child publication consumes that exact reservation atomically; a model-only child cannot reuse the allocation. Cancelling cleanup of an unbound checkout restores the reservation. An unknown creation or removal outcome keeps it blocked across restart. These are lexical path checks; the host still verifies physical isolation.

After publication, an empty Sandbox can use a checkout subdirectory, but it must close before Git cleanup. Keep new source roots and working directories outside the entire checkout until removal. The host must also keep unpublished destinations separate: an opaque reservation for an exact path does not identify its ancestors.

For recursive children, run `aw subagent cleanup <id>` from the leaves up. The checkouts are siblings on disk, but Git discovery for each removal uses the direct parent’s checkout.

The `agent` constructor returns the child’s Agent ref. An operation-scoped policy delegate is different: the original executor supplies the only Tool result, not the delegate’s prose or its internal Session ID.

For a live child, a foreground replay of the original Tool call resolves the first child Input and its authorized Turn result. If the original result cannot be proven, replay reports the child’s current status. Keep the call identity, parent Turn and child reference if the application needs to correlate a later read. Read the delegation counters and original relation with `aw subagent list --output-json`. An embedding that drives an owner-delegated child calls `SessionHandle::start_delegated_invocation` before dispatch. It records the provider intent, reserves the original allocation’s model attempt and consumes any claimed continuation in one transaction. [Runnable consumer](../../examples/sdk-client/README.md#select-a-harness-for-an-owner-funded-child)

A finite Job wake or direct-parent `jobs_send` reserves continuation capacity
with Queue custody. Only this projection can create a `jc_` Queue ID;
ordinary enqueue and prepared sends cannot take it. The original Queue
claim ties the reservation to the exact delegated child branch and Turn.
An older item without a reservation stays Pending and can be discarded.
A Pending discard releases any original reservation with `Deleted`; replay
returns that receipt without rearming it. Neither reservation nor claim
is model dispatch.

### Coordinate child work

Each separately submitted Input needs one stable key. To chain two child runs, observe the first Input's settled Turn, read its authorized answer through `jobs.get`, then submit that answer as part of the second Input. Before sending, commit the source child’s exact Input and Turn identity together with the application’s decision, the original parent origin and the full keyed `agents.send` request for the second child. If the reply is lost, look up the send key with `operations.get` at that parent. Use the second child’s creation key and the saved send key to read its exact Turn. [Runnable two-child handoff](../../examples/sdk-client/README.md#recover-a-handoff-between-two-children)

The stock coordinator reads `system.describe` limits before saving a decision. It sends a complete answer verbatim when the destination accepts it. For text the destination cannot carry directly, blank text or a collision with the application’s marker, it uses a labelled JSON string. A direct send and an initial task accept different control characters. The coordinator checks the final UTF-8 size and refuses an oversized handoff before saving or submitting it. Replay reads the original saved request. [Text representation and examples](../../examples/sdk-client/README.md#recover-a-handoff-between-two-children)

When the decision depends on the reviewer’s selected harness, read the destination’s Agent snapshot through its creation key. On the stock Linux owner this requires `--server-control-child-agents`. Save `value.selected_harness.binding` and set the send’s `expected_revision` to `value.agent.revision` from **the same snapshot**. A fresh send checks the Agent revision when it enters the queue. If another client changes the harness and then restores the same revision, the saved precondition still detects the change. A stale send can return `conflict/unknown`. Inspect the original key before making another decision.

Queue acceptance can precede Turn admission. Before using a settled review, compare its `admitted_harness.binding` with the saved binding, including the child ref, harness revision, digest and binding revision. A mismatch leaves the original Turn available for inspection. A subsequent change to the child’s live binding has no bearing on a Turn already admitted under the saved binding. [Stock reviewer binding example](../../examples/sdk-client/README.md#recover-a-handoff-between-two-children)

When the destination can be created after the source settles, put the complete answer in the new child's `task`. Checkpoint the source Input and Turn with the parent origin, creation key, title, task and selected harness revision before calling `agents.create`. After a lost reply, read the creation key at that parent. An applied receipt identifies the child and, under current authority, its original `initial_input`. If that Input is still pending after shutdown, replay the saved creation on an owner authorized for the task and revision. The creation can wake its original, unedited Input when it is next in the queue. Observe the Turn with just the creation key. [Runnable sibling handoff](../../examples/sdk-client/README.md#recover-siblings-sharing-a-tool-root)

For a taskless destination that must survive an owner restart before submission, also save its original creation request and publication ID. On reopening the same parent Session, look up the send key first. If lookup returns no send receipt, verify the original child ref and publication ID, replay that child's exact `agents.create` request to start its worker, and send the saved Input. An already settled send needs only receipt and Turn reads. The stock consumer selects reactivation when it saves the handoff.

If the send receipt is already `pending`, the owner has accepted the Input. Its `request_id` is stable and the pending receipt has no Turn ID. The coordinator's `--inspect` reads the saved send key once at the original parent and returns the current receipt, including on a read-only reopen. Replaying the original taskless creation restores the child worker. Ordinary send replay reports the same Input. To run the pending Input, call `Client::into_control_for_child_resume(&parent, &creation_key, &send_key)` on an owner offering `control-child-resume`, then submit the saved target, key, text and original optional revision through that connection. MCP Work makes the same selection with `--mcp-child CREATE_KEY --mcp-resume-pending SEND_KEY --mcp-writes agents.send`. Attaching only selects the Input. On the subsequent call the worker can claim the original, unedited Input when it is next in the mailbox. Use `operations.get` to track it through settlement. A separately planned fresh send can still wake the worker to process eligible Inputs in normal order. [Running example](../../examples/sdk-client/README.md#recover-a-handoff-between-two-children)

At the Store boundary, holding admission stops future Turns but still allows authorized edits to a pending Queue item. Once the recipient Agent starts closing, `actor_queue_update` cannot replace its payload. The existing receipt remains inspectable; an owner can still explicitly delete an unclaimed item. Queue retirement commits the receipt before unlinking its ciphertext. If cleanup fails, check `actor_queue_fact`; after restoring the original vault, use the owner’s bounded `actor_reclaim_retired_custody` rather than repeating the disposition.

A native driver uses `actor_queue_claim_selected_for_driver` with `QueueDriverInput::Next` for ordinary work or `QueueDriverInput::Direct(&send)` for one prepared Send. The mailbox still picks the head. An edit can change priority but keeps the original enqueue position for ties. Historical model Queue receipts grant no new writes.

The sweep checks the Session owner, current writer and queue/notice ledger before opening the vault. With nothing left to reclaim it returns zero counts without needing a key. If a retired reference still needs inspection and the vault material is missing, restore it and retry the sweep; missing custody is not evidence that the file was already removed.

`actor_notice_prepare` checks the writer, branch, request ID, sender sequence and capacity before it opens the vault. A successful `Prepared` receipt records custody only; `Accepted` requires a separate Runtime mailbox receipt. Restoring a missing vault does not deliver a Notice.

A private Notice read is not an ACK. If `actor_notice_ack_read` returns an I/O error, inspect `actor_notice_fact` before retrying. `Read` at the next revision means the ACK committed, not that its encrypted file was removed. Restore the original vault and use `actor_reclaim_retired_custody` for cleanup. An `Unknown` Notice retains its own file pending inspection; neither recovery step redelivers it.

Direct Queue enqueue checks the current writer, recipient, requested revision and queue admission before writing new ciphertext. `actor_queue_update` checks the exact pending revision before opening the existing vault. With the key offline, a stale edit still conflicts; an otherwise valid edit cannot replace the payload until the original vault is available.

A Queue claim opens the existing vault only for a selected Input. An empty mailbox needs no key. If another driver holds the execution root, the Input stays pending; releasing that root does not grant access to its ciphertext. If the key is missing at claim time, the claim and root reservation do not commit. Restore the original material before trying to claim that pending Input again. This is not permission to replay an already claimed Input.

`SessionStore::reconcile_native_turn` accepts direct native tools and foreground native Graphs in the same original Run. A Process-capable Graph requires `reconcile_source_turn` even if no shell ran. Both check the complete named bindings and original release or no-start evidence. Neither method supplies missing physical proof or retries a Tool. A `closing` Agent can settle the original Run without reopening admission. This does not consume a pending successor or finish close. See [native Turn recovery](CLI.md#recover-an-interrupted-native-turn).

Both methods can commit an original Input and Queue disposition before returning an error from ciphertext cleanup. Inspect the original facts first. After restoring the original vault, exact reconciliation can finish the missed unlink without repeating the Turn. A changed Agent revision wakes local status readers on commit, independently of cleanup.

A SQLite backup retains draft IDs and revisions, not their encrypted text. With the vault unavailable, `host_inputs_list` can still identify the saved drafts; reading the text or adding another draft requires the original master key and items. Listing an empty plan does not initialize a vault.

For [same-Turn recovery](#recover-a-same-turn-steer-or-interrupt), inspect steering receipts separately from the original Actor Input.

New steer requests share a 4,096-record audit limit per Session. Preparation can return `Error::Limit` before the audit is full: each `Prepared` request still needs room for up to two more records, and each `Accepted` request needs one. Rejecting a prepared request can release unused capacity; it does not erase its records.

Actor Control has a separate 8,192-record limit per Session. A new Control needs three available records: `Prepared`, the outcome, and an explicit inspection if the outcome is `Unknown`. While a Control needs inspection, another Control cannot take its place. Inspection records what the owner observed; it does not resend the Control or prove its effect.

Reopening a read-only browser Agent view finds the child’s committed history in the original Store.

A host can submit work to several Control-created children at once. Within one Store, the native bound workers serialize ordinary Turns that share the same tool root. Execution order across sibling queues is unspecified. While one child holds that root, a sibling’s original Input stays `pending` with no Turn assigned. Keep the send key and the creation key (only the creation key for an initial task). Read `operations.get` while the Input waits. Once the journal admits the Input, a child Turn attachment can use `jobs.get` during execution. For a follow-up, use `Client::into_control_for_child(&parent, &creation_key, Some(&send_key))`. The same keys and Turn ref continue to work after settlement.

To cancel an admitted private child Turn, select `jobs.cancel` and `--server-control-child-cancel` on the owner. Call `Client::into_control_for_child_cancel(&parent, &creation_key, send_key.as_ref())`. For the initial task, pass `None`. Use the exact `selected_child_cancel_turn()` as the target of `jobs_cancel` and save a new cancellation key before sending. Recover it at the parent with `operations.get`. The original Actor checks the queued Input before signaling, so a retry during a later Turn can recover the original cancellation without interrupting that later Turn. [Attached MCP commands](../../crates/aw-mcp/README.md#cancel-an-admitted-private-child-turn)

On graceful owner shutdown, an admitted Turn can finish while an unclaimed sibling stays pending. Reopen the same parent read-only to inspect both receipts. To run the pending original task, enable task-bearing creation and replay its original key and spec. The creation wake can claim the original, unedited Input when normal queue ordering selects it. An independent wake can drain other eligible Inputs. [Stock sibling workflow](../../examples/sdk-client/test_owner_siblings.py)

An ordinary child needs the shared root to be free before its Turn can begin. If the parent Turn holds that root, return from the Turn and observe the child from the SDK or a later Turn. A model-only delegated child can run alongside its parent when the Store verifies the original delegation. An interrupted Run or an unresolved effect still requires inspection. This also applies to an Input already accepted by an earlier binary that failed to start its Turn. [Journal admission](../../crates/aw-store-sqlite/src/journal.rs) · [Queue driver](../../src/agent_lifecycle/driver.rs)

## Try the native Context and Strategy recipes

- Give `RecentPinnedContext` the exact ordered evidence refs and a budget for UTF-8 attachment bodies. It considers the newest occurrence first and skips oversized bodies by default. Call `recipe.with_prefixes()` to keep the longest nonblank UTF-8 prefix that fits when an exact source match exceeds the remaining budget. The recipe charges the bytes kept. If a character would cross the limit, older occurrences can use the spare bytes. Both modes return retained occurrences in the owner's capture order. A successful admission consumes or discards every captured occurrence. [Runnable pinned-context example](../../examples/sdk-context/examples/recent_pinned.rs)
- [Plan/work/review](../../crates/aw-host/examples/plan_work_review.rs): run `cargo run --locked -p aw-host --features pipeline-strategy --example plan_work_review -- 3 'Fix scrolling'`. The caller explicitly approves the plan and reviews the formatted bullet before emission. Each credit advances the original admitted pipeline; it does not approve a gate. This local example uses in-memory SQLite and deterministic work, not a paid Agent or delegated child.
- [Reviewer and planner](../../examples/sdk-client/README.md#select-a-harness-for-an-owner-funded-child). The application supplies each child's name, instructions and task through the ordinary harness and Agent constructors. It decides how to use the answer. The host enforces tool, disclosure and spending authority.

### Explain which one-shot attachments a Turn used

Inside a native `ContextProgram::project` callback, pass its `ContextInput` to the recipe once. Use the attachment's `node_id` to distinguish repeated occurrences of one artifact. Whole bodies yield `Selected`. With prefixes enabled, `SelectedPrefix(prefix)` gives the exact byte count and `prefix.text(&block.text)?` borrows the retained text. Skips yield `SourceMismatch` or `OverBudget { remaining_bytes }`. The borrowed block supplies the artifact ID, body and ordered source references under the original capture's authority.

```rust
let mut decisions = Vec::with_capacity(input.blocks().len());
let projection = recipe.project_with(input, |block, decision| {
    decisions.push((block.node_id.clone(), decision));
})?;
```

Return the projection to the Agent. The callback describes a proposal. Admission rechecks the capture and current authority. For a settled Turn, an authorized ContextFlow plan selecting its source node carries `one_prompt_context` in that node's evidence. Current admissions retain artifact order, repetitions, admitted text, source references and any strict byte prefix. Legacy membership alone cannot establish order or repetitions. Preparing a plan persists it and needs target-write and source permissions. Read a saved plan with `SessionStore::context_plan(actor, &plan_id)` under current grants.

The example compares the admitted items with the messages the fixture provider received. One Turn selects the same status note twice, once as a seven-byte heading and once in full. Only the shortened occurrence records `prefix_bytes` for that note. Both carry its original source references. The application keeps its own discard reasons. A later reader of the Turn sees the admitted evidence. Run `cargo run --locked --offline -p aw-context-example --example recent_pinned`. [Example source](../../examples/sdk-context/examples/recent_pinned.rs)

## Choose an HTTP adapter

```rust
use aw_providers::{config::{Preset, Profile, ProviderKind}, LazyHttpProvider};
use std::time::Duration;

let profile = Preset::named("moonshot-anthropic").unwrap().profile();
assert!(profile.supports_tools()); // wire capability, not a grant
let http = LazyHttpProvider::new(profile, Duration::from_secs(60))?;

let local = Profile::for_endpoint(ProviderKind::Openai, "http://127.0.0.1:8080/v1");
assert!(local.api_key_env.is_none());
```

A profile is a connection, not a singleton per provider or model:

```rust
use aw_providers::config::{FileConfig, Profile, ProviderKind};

let mut file = FileConfig::default();
for (name, port) in [("desk", 11434), ("lab", 11435)] {
    let url = format!("http://127.0.0.1:{port}");
    let mut profile = Profile::for_endpoint(ProviderKind::Ollama, url);
    profile.model = Some("shared".into());
    file.add_connection(name, profile)?;
}
let lab = file.connection("lab").unwrap();
assert_eq!(lab.base_url, "http://127.0.0.1:11435");
```

`add_connection` validates and inserts in memory. It rejects duplicate saved
names; it does not persist, select a default or grant access. `connection`
and `connections` resolve saved names ahead of built-ins, offline.
Use `ProviderKind::Openai` for Chat and select `Dialect::DeterministicText`
for a deterministic text listener, independent of port. The existing
`OpenaiText` selector retains its destination identity.

`Preset::profile` includes the preset's key reference, if any; `Profile::for_endpoint` selects none.
Neither reads credentials nor discovers models. Inspect `profile.adapter()` for
protocol, dialect, prompt and tool constraints. `adapter.endpoint` owns
the credential scheme and catalog route. Use `profile.apply_api_overrides`
rather than mutating just the URL. Bind accounts and tools separately.
Use the profile constructors rather than struct literals. New optional fields
`capabilities` and `model_capabilities` declare connection and exact-ID constraints.
`profile.resolve_capabilities(model)` performs no I/O. A false limit wins;
positive local declarations never implement an absent encoder. Use
`selection.supports_tools()?` for the authorized **selected** model, not
the protocol capability alone. A stale grant or failed
metadata callback is an error. Revocation during the protocol check stops
the subsequent metadata lookup. HTTP adapters report alias-only resolution;
no exact model pin or remote cancellation is inferred. Catalog reads overlay
discovery for presentation. Dispatch never consults a mutable cache.

`Cache::default_user()?.for_connection(name)?` selects the named price layer.
The unscoped Cache retains endpoint-level semantics. Prices are estimates.
`profile.resolve_model(id)?` returns the local `ModelContract` including the
selected typed `GenerationOptions`, request token limit and temperature.
Use `profile.validate_generation(id, messages, tools)?` to also check active
thinking and tool history. `Cache::detail(&profile, id)?` optionally
returns that contract beside source facts, projected limits, effective
pricing and observation freshness. It reads local files and may verify the
selected key. `discovery::fetch_endpoints(&profile, id).await?` is a separate,
explicit public OpenRouter request. No catalog reads during generation.
See [provider routes](../../crates/aw-providers/README.md#extend-a-route).

## Resolve a Session model policy

Use [the same typed policy](../../crates/aw-providers/README.md#layer-model-settings)
for a provider, workspace, project or Session. The trusted host authenticates
the identities, chooses the canonical root and authorizes changes. Policy
data does not establish membership or grant access.

```rust
use aw_providers::config::{ModelPolicy, ModelScope, ModelSettings};

let scope = ModelScope {
    organization: Some(domain_id),
    user: Some(actor.clone()),
    workspace: Some(workspace_id),
    project: Some(canonical_root),
};
let mut base = policies.resolve(&scope, "work", connection, None)?;
base.select_policy_default()?; // only when opening a new target without an explicit choice
let session = base.with_session_policy(Some(ModelPolicy {
    defaults: ModelSettings { max_tokens: Some(1024), ..Default::default() },
    ..Default::default()
}))?;
let contract = session.resolve_model("writer")?;
let sources = session.policy_sources("writer");
let explanation = session.explain_model("writer")?;
let restored = session.with_session_policy(None)?;
```

- `ModelPolicies::resolve` accepts a raw Profile. For TOML, set
  `file.model_scope` before `file.connection(name)` or `file.connections()`.
  The resulting Profile already has the matching layers. Use that **same**
  snapshot for catalog reads and the selected HTTP executor.
- Populate `policies.user.base` for personal choices; `user.workspaces`
  and `user.projects` specialize them without modifying shared defaults.
  Each layer targets all, API kind or named connection. The same shapes
  under `users` apply to an exact principal.
- `explain_model` reports contributing setting groups, inactive personal
  preferences, numeric bounds and effective writer sets. Use
  `allows_session_override(model, ModelField::Compaction)` for an external
  Session menu. Permission to edit is not validation of a proposed value.
- `with_session_policy` returns a new validated Profile; siblings and the
  saved file are unchanged. Replacing a running provider is an owner action,
  not a mutation of a shared client. Check the settled boundary, retain
  history, preserve grants and revalidate the chosen model at activation.
  Scope and Session bindings are not serialized with the Profile.
- `Cache::view` and `detail` are offline. `refresh` is explicit. The
  returned `ModelView` keeps the observation, projected capabilities, source
  layers and local contract distinct. `detail` resolves only the requested
  ID after merging sources. The profile and stored observations still
  require validation. A corrected tool claim is never a ToolPolicy grant.
  Use `profile.selected_compaction()` for the selected model's defaults
  before installing a live menu.

### Preflight exact results and requests

- Implement `NativeToolApproval::check_receipt` to bound all mandatory results
  **before** prompting. `ApprovalRequest::result_budget` uses the current
  call's actual allowance. Recheck with the approved `ToolContext` before
  mutation. `ToolOutput::require_exact` refuses incomplete output and accounts
  for the model-visible error envelope. A complete error is not a success.
- `Agent::load_history_with_requests(history, journal)` explicitly enrolls
  a trusted `RequestJournal` with a stable scope and owner incarnation.
  `start_planned_invocation` replaces, never supplements, the ordinary start.
  Use `plan.request()`, `plan.context()` and `plan.remaining_bytes()` for the
  exact text attempt. Move `plan.into_start()` into the same owner transaction
  as the reservation. No network I/O or second transcript. Ordinary history
  binding clears enrollment. Request-dependent journals must refuse plain
  starts. No private continuations, media, resident/delegated execution,
  compaction windows or exchange claims on this path.
- In `Provider::invoke` require `call.require_admission()?`, match the
  original selection, journal and owner, consume only that preparation,
  then `call.revalidate()?` at physical dispatch. An identity alone is not
  admission. Keep the original writer's possible-send marker and separate
  physical receipts. Reconcile unknown outcomes rather than replaying.
- `aw_agent_core::runtime` re-exports the kernel types used by the controller,
  including `ActorMessage`, `MessageKind` and `ControlScope`.
  `aw_control::json` (`json` feature) provides `size`, `size_within` and
  bounded `to_vec` independently of the control wire protocol.

### Port a Rust host

The Rust source changes below do not change stored Turn, SQLite, JSONL
or delegated wire formats. Migrate trait implementations and callers together.

- Start with `Agent::builder().model(provider, options)` or
  `Agent::builder().provider(selection)`. Attach optional callbacks to
  the request, then await it once: `agent.prompt(text).on_event(report).await?`.
- Replace `prompt_as` and `prompt_*with_options` with `generate` using
  `Generate::text` or `Generate::new`. Use `.using(&selection)` to pin the
  caller's selection. Trusted hosts use `generate_from` with provenance and
  explicit selection. Use `.on_output(&mut callback)` instead of `.deliver`.
  Adapt an infallible observer with `|event| { observe(event); Ok(()) }`.
  Direct and managed calls return `Turn`; use `record()` or `into_record()`
  for persisted `TurnRecord` (the existing `conversation::Turn` format).
- Replace the controller's `run_once*` combinations with a bound Session or
  use `controller.drive(&mut agent, selection, &verify)` inside an existing
  host's permit. Supply `Some(&selection)` or use `None` only where an
  authenticated default already applies. Call `run_next()` explicitly.
- Replace `stream`, `stream_tools` and `invoke*` with one `Provider::invoke`.
  Forward `ModelCall` without rebuilding authority from its context. Recheck
  `call.revalidate()?` after waits and immediately before each send. Direct
  execution carries no Agent authority; bound identity is not admission.
- A text provider needs just the execution method. Override `preflight` to
  accept additional requirements. A successful preflight does not grant
  access to credentials, tools or private continuations.

```rust
use aw_agent_core::{ModelCall, ModelFuture, ModelOutput, ModelReply, Provider, Usage};

struct Local;
impl Provider for Local {
    fn invoke<'a>(&'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        Box::pin(async move {
            call.revalidate()?;
            out.text("Ready.")?;
            Ok(ModelReply::answer(Usage::default()))
        })
    }
}
```

- Use `out.text` for deltas, `text_boundary` for adjacent distinct text
  parts and, with media enabled, `out.media` for a complete validated part.
  Propagate writer errors. Direct callers save reported usage, then call
  `out.settle(result)?` on the invocation result. This catches ignored writer
  failures and false non-dispatch claims after output. Use `out.into_result()`
  for the writer error alone. Return `Finish` via `ModelReply`, not an answer
  body plus a second copy in the stream. `ModelReply::calls` checks a
  nonempty batch; only Agent admission can authorise execution.
- Return one `retry_projection` by `RetryKind` or `None`. Do not infer
  opening eligibility from empty declarations. An exact projection is not
  permission to retry.
- `TurnJournal` takes `TurnAdmission`, `InvocationStart` and `TurnSettlement`
  at separate transaction boundaries. Check `into_plain()?` before using a
  plain journal. A prepared context read never consumes attachments. A
  captured empty selection is not an uncaptured read. Reject unsupported
  evidence before an effect, and preserve payment even if attachment fails.
- Use `RoundPolicy` to shrink the eligible offer and check `Proposal::Calls`
  or `Proposal::Final`. Revalidate the call after async setup, before sending.
  Both `Tool` and `NativeToolApproval` require `Any` (no borrowed host state).
  Return `Some(self)` for reviewed tools: approval and execution must use the
  same concrete instance. No fallback to ordinary execution.

### Select already admitted text

With `aw-tools` feature `read`, use `read::select(text, first, lines, bytes, stop)`
for a borrowed whole-line window. Charge `raw.len()` with original terminators;
`has_more` describes the suffix. Compile `search::LineMatcher::literal(pattern)`
or `::regex(pattern, ignore_case)` once and iterate `matches(text, stop)` for
one borrowed result per matching logical line. Handle cancellation as an error.
These helpers never open or classify a file. Keep admission, revision, scan
and disclosure budgets at the original owner.

### Stage one model response

- Derive `let spec = call.request().response_spec()?` after freezing the offer,
  or build `aw_agent_core::response::ResponseSpec` from the exact inputs of
  your own encoder. Limit calls and output before dispatch. No implicit tools.
- `let mut stage = spec.stage();` gives one private `stage.writer()` for text,
  media or indexed assembly. Use `stage.settle(result)` for a provider reply
  or `stage.finish(result)` for a decoder's `ModelResponse`.
- Only `ModelResponse::Reply` has a candidate terminal. Inspect `reply()`
  and `answer()`; consume a selected capture with `forward(out)`. This does
  not make a failing destination transactional. If private Tool replay
  binds assistant text, use `into_call_parts()` to keep both together;
  `forward` refuses to discard that text or publish it as an answer.
  `ModelReply::refusal_text()` is private, never an answer or history.
- Before any physical dispatch becomes possible, mark the **original**
  `ModelOutput` with `note_possible_dispatch()`. A hidden paid send followed
  by an unsent correction cannot justify `BeforeDispatch`. This marker is
  not a receipt: reserve, authorize, observe and settle each send separately.

### Use a restricted sender

- Build `aw_providers::PreparedRequest::new(profile, request, evidence)?`
  from a borrowed `ModelRequest` with public text history and function
  declarations. No credentials, private replay or dispatch authority. Use
  `OrderedMessages::new(messages)?.groups()` to trim whole proposal/result
  groups. Retain the original IDs and independently verify prior receipts.
- Authorize the exact destination and body. After validating the HTTP
  envelope, call `prepared.decoder(&mut observation, out)?`, then
  `decoder.push(chunk)?` for each chunk and `decoder.finish()?` only on
  clean EOF. Drop on cancellation or transport failure. Use a fresh
  observation for each send, even for rejected or unconfirmed responses.
- `ResponseEvidence::Protocol` uses native framing and finish rules.
  `MeteredTokens` requires streamed Chat with usage. Stage text privately
  if a correction is possible. `DecodedResponse::Rejected` carries a count
  and fault, not executable calls. Discard rejected text, settle the send
  separately and never infer retry permission from the fault.

When **you** own encoding, disable `aw-providers` default features for a
codec-only build. Use `aw_providers::codec::ResponsePlan::native(profile, &spec)`
or [bind metered Chat](../plans/provider-contracts-2026-12-20/RESPONSES.md#restricted-sender-example).
Indexed calls are opt-in. Raw argument and compact JSON limits are separate.
Feed `plan.decoder(&mut observation, stage.writer())?` incrementally; consume
`finish_model()` only at clean EOF. Check `observation.token_overrun()` even
on failure. A typed rejection never grants retry or execution.

For canonical Chat billing counters, configure the reader before binding:

```rust
use aw_providers::codec::chat::{Aliases, Completions};

let plan = Completions::metered(limits)
    .usage_aliases(Aliases::Ignore)
    .validate_usage(|u| {
        u.cached_input().valid_if_present() && u.reasoning().valid_if_present()
    })
    .bind(&spec)?;
```

This allows absent detail objects and zero counts, but not null objects or
missing counters. `Ignore` excludes top-level `prompt_cache_hit_tokens` and
`prompt_cache_miss_tokens`. `Reject` forbids either key; the default
`Recognize` checks and merges them. Neither alias fills a missing canonical
detail in the validator. The predicate runs before EOF, not at settlement.

### Continue or erase under owner custody

```rust
let mut session = controller.attach(agent, SessionJournal::Attached, verify_input)?;
let next = session.turn(&selection).cancel_on(&stop).on_event(report).run_next().await?;
```

- Keep the controller for Stop. Choose `Memory`, `Attached` for an
  already bound journal, or `Recorded(history, journal)` /
  `Requests(history, journal)` for a fresh Agent. Only the last variant
  newly enrolls public request disclosure. A verifier checks the actual
  claimed Input once. Empty or paused: `Ok(None)`. As with direct prompts,
  `.on_event` observes lifecycle facts before the optional `.on_preview`
  or `.on_output` sink. Both callbacks may fail.
- **Opt-in journals only.** Implement the [exchange protocol](../plans/shared-agent-apis/CONTINUITY.md#sealed-successor-not-transcript-replay)
  on the same owner. For a full successful group of versioned public Reads,
  commit the last receipt and checkpoint together. Inspect with
  `journal.checkpoint(turn_id).await?`. Use
  `session.turn(&selection).resume(&checkpoint, operation).await?`
  for the retained abandoned claim, or `agent.turn(&selection).resume(...)`
  for direct work. No mailbox reconstruction, repeated verification or new
  Input. Only the verified claim on the original journal, scope, owner
  incarnation and Tool issuer qualifies. A claim must fence older writers. Commit its consumption,
  `start.managed_admission()` if present, reservation and invocation start
  atomically at ordinary or request-aware admission. Dropping `resume`
  during claim or before settlement fences the Agent for inspection. Only
  return `Denied` or `Conflict` from `claim` for a confirmed refusal, never
  for an uncertain commit.
- **Enrolled hosts only.** Under quarantine, open
  `aw_store_api::erasure::Erasures::open(store, authority)` (feature
  `erasure`; Host supplies the scoped request adapter) with the
  [independent suppression authority](../plans/shared-agent-apis/CONTINUITY.md#required-host-boundary).
  Inspect one canonical Session root, begin with that comparison and a stable
  `OperationKey`, and use `status` and bounded `advance` under fresh authority.
  `Fenced` is not `Complete`. Missing suppression must prevent opening.
- Neither protocol is enabled on stock SQLite, JSONL, PostgreSQL, worker or restored
  Sessions. No wire operation, State migration or authority to activate a copy.

### Override one request

Use the selected HTTP profile and a memory-only Agent. No new client,
catalog refresh or Session edit:

```rust
use aw_agent_core::Generate;
use aw_providers::config::RequestOptions;

let request = RequestOptions { max_tokens: Some(768), ..Default::default() };
let contract = session.resolve_request("writer", &request)?;
let sources = session.explain_request("writer", &request)?;
let request = Generate::text("Review the diff").settings(request);
let result = agent.generate(request).await?;
```

- Request settings: `max_tokens`, `temperature`, `reasoning_effort`,
  [typed native options](../../crates/aw-providers/README.md#choose-a-request-dialect).
  Reset these with `max_tokens`, `temperature`, `reasoning`, `options`
  or `all` (generation only). Shared bounds and explicit writer lists still
  apply. `OverrideScope::Request` is independent of `Session`.
- `resolve_model` describes the local settings. `resolve_request` and
  generation also check the effective maximum against local context
  limits. An OpenRouter reasoning budget must leave room for an answer,
  even when no maximum was set. No prompt sizing or implicit cache read.
- The AW facade validates executable OAuth and persisted server profiles
  before registration, including options on other exact models. An invalid
  replacement leaves a live selection usable. Explicit server selection
  checks persisted authority first and reads the server secret only at use.
  An OAuth connector and host ID must appear together, without an API key
  reference. With no effective models, `register_oauth_profile` withdraws
  the account without refreshing.
- For ChatGPT-plan OAuth, `resolve_model` retains saved metadata.
  `validate_generation` and the wire omit advisory `max_tokens` and
  `temperature` after all layers resolve. The adapter refuses numeric
  constraints and any effective value set by the Session or subject to
  restricted writers. This happens before token refresh. A saved preference
  is not an output guarantee.
- On an already selected account, HTTP media and visible tool checks use
  the resolved request, including any snapshot restrictions. The adapter
  must still implement tools and the Actor must still have permission.
  Session activation and `selection.recorded_inference()` remain separate.
- The original Turn retains these options across tool calls and explicitly
  allowed pre-dispatch retries. Later Turns and auxiliary calls do not.
  No durable Input, frozen harness, delegated transport or OAuth support.
- Custom providers can define `From<YourSettings> for GenerationSettings`
  using `GenerationSettings::new`, then accept `.settings(your_settings)`.
  Inspect `intent.options().generation::<YourSettings>()?`
  in `Provider::preflight` and use `call.request().options()` in `invoke`.
  A mismatch is an error. Keep settings out of messages and journal records.
  Preflight exposes only input descriptors, never the prompt or media bytes.
- `RequestSupport::text(supports_tools).with_facts(facts, limit)` replaces
  recorded facts for this request. Use `ToolInputLimit` to restrict
  projected input to history only (no declarations) or no tools (no
  declarations, calls or results). Independently, setting
  `ModelFacts::requires_tool_continuation` to `Some(true)` requires private
  context on every assistant message if the input includes any tool
  declarations or prior calls. The Agent checks after Prompt hooks and
  tool filtering, before `Started`, and rechecks before each follow-up.
  Keep dispatch checks for all invocations.

### Require a model snapshot

For a live HTTP Turn, pass an admitted request **instead of** the plain
`RequestOptions` above. Select evidence before starting the Turn:

```rust
use aw_providers::catalog::Cache;

let admitted = Cache::default_user()?.admit_request(&session, "writer", request)?;
let observed_at = admitted.fetched_at();
let caps = admitted.contract().capabilities;
let request = Generate::text("Review the diff").settings(admitted);
```

- Offline selection may resolve the configured key. Requires discovery
  enabled (cached or online), an exact provider observation no more than
  24 hours old and the same destination, credential and local model contract
  at use. Manual catalogs, configured IDs and bundled references do not
  substitute. Expiry during tool follow-up stops dispatch; no implicit refresh.
- [Admission](../../crates/aw-providers/src/catalog/admission.rs) checks
  known text, tool, media and reasoning restrictions, retirement and output
  limits. Excessive `max_tokens` fails rather than being clamped. Unknown
  fields do not prove support. No prompt token count, serving-endpoint pin,
  price guarantee or grant. No change to other Turns or Agent metadata.
- When OpenRouter supplies a [parameter list](../../crates/aw-providers/README.md#resolve-model-capabilities-and-rates),
  admission checks the resolved settings, including inherited values and
  explicit zero. Turn preflight checks a strict schema against the same
  selection, even if attached later. It never drops an unsupported setting.
- Outside OpenRouter, native OpenAI-compatible Chat and Responses discovery
  keeps empty parameter lists but uses nonempty names only as tool evidence.
  In contrast, `ModelInfo.facets.supported_parameters` supplied to
  `Cache::store` lists normalized controls. On Chat, `["tools"]` there
  excludes `max_tokens`, including a cap inherited from exact-model policy.
  A local limit shown by `Cache::detail` does not imply admission.
  Native Ollama always sends `think`, even after a reset (`false`).
  An empty parameter list rules out both values. A list such as
  `["temperature"]` rules out `max_tokens` but does not establish
  whether the model accepts the native switch.
- Keep this process-local. The selection and key verifier are not request
  JSON, history or durable configuration. A cache edit cannot change the
  selected evidence. For a new selection call `admit_request` again.

## Bound chat spend in SQLite

Use `aw_agent_core::budget::{ChatBudget, ChatLimit}`. Set each rule's
`limit` to `ChatLimit::Attempts(u32)`, `ChatLimit::Tokens(u64)` or
`ChatLimit::UsdMicros(u64)` (millionths of USD). Token and USD amounts
must fit `i64`. Install once before sharing the Store; reinstall on reopen.
[Scopes and renewal](STATE.md#chat-attempt-budgets)

- `store.install_chat_budgets(&rules)?` is for attempts only. The stock CLI
  has no trusted per-attempt bounds and must refuse `tokens` or `usd_micros`.
- `store.ensure_chat_budgets(&rules)?` installs attempt rules if absent or
  checks an exact match with the owner's rules. Empty input clears nothing.
- Bounded installation requires `Some(bound)` for each limited spend unit.
  The **executor** must enforce those maxima on every chat invocation,
  including hidden provider work, retries and delegated calls. An output
  cap, price estimate or [HTTP meter](#meter-http-attempts) is not proof.

```rust,ignore
use aw_store::ChatSpend;

let maximum = ChatSpend { tokens: Some(token_bound), usd_micros: Some(cost_bound) };
let owner = store.install_bounded_chat_budgets(&rules, maximum)?;
// After this invocation is terminal, with authoritative token evidence only:
owner.settle(session_id, turn_id, ordinal, ChatSpend {
    tokens: Some(actual_tokens), usd_micros: None,
})?;
```

Keep `aw_store::ChatBudgetOwner` private to the execution owner, not the
Agent. It is bound to this open Store and restore generation. For attempt-only
balances, use `install_bounded_chat_budgets` with `ChatSpend::default()`.

- `owner.status(&handle)?` returns `ChatBudgetStatus` for the next ordinary
  Turn: an optional block and matching `ChatBalance` rows (spent, held,
  available, renewal). Held includes live Queue execution permits and
  first-call reservations before `InvocationStarted`. `available: None` means missing accounting evidence.
  Both status reads require View and Submit. For participants use
  `handle.next_chat_budget_block()?`, never shared totals. Neither read
  reserves capacity.
- To change amounts while the Store is open, retain `let prior = owner.rules()?`,
  edit a separate `prior.to_vec()`, then call `owner.update_limits(&prior, &edited)?`.
  This returns the next snapshot. A stale or reconstructed snapshot fails,
  even after a change back to equal values. Keep rule order, units, periods,
  defaults and scope selectors fixed. Updating amounts doesn't clear holds,
  reset usage, revoke an in-flight call or write your configuration file.
- For `QueueAdmission::Deferred(wait)`, use `wait.renewal_delay()` and
  `wait.blocked()?` before retrying the original claim. Budget waits track
  `renews_at` (UTC Unix microseconds) and, when `awaiting_settlement`,
  Store changes that may release holds. While the installing owner retains
  its capability, adjustable limits also wake parked work on a policy change,
  including a lifetime cap without a reset. Always recheck admission.
- Settle the original Session, Turn and one-based invocation ordinal. Supply
  authoritative actuals for at least one reserved unit. `None` leaves the
  other hold intact. Exact repeats neither debit again nor wake parked
  work. The Store refuses active, missing or conflicting reservations.
  Report overruns in full. A disproven bound blocks new starts even after
  renewal; reopen with a corrected bound. Settlement doesn't make an
  unknown result safe to retry.

With any token or USD rule, the SQLite journals refuse unbounded side/title,
summary and routing classifier attempts, including child routing. This is
[chat accounting](STATE.md#bounded-chat-spend), not a general billing limit.

## Meter HTTP attempts

For native HTTP generation and standalone Responses compaction, configure
`Meter::before_send` for a nonblocking metadata-only veto and `on_started`
for first transport poll observation. A false or panicking gate withholds
the send; it cannot approve, retry or bypass final authority checks. Join
started and finished notifications by `AttemptId`, not model or Turn alone.
A start is neither a server ACK nor evidence of a charge.

Attach a trusted, nonblocking callback to `HttpProvider` or
`LazyHttpProvider`. Example with a selected `profile`, `model: &str`
and a known local rate card:

```rust
use aw_providers::{catalog::Cache, metering::{CreditPolicy, Meter}, LazyHttpProvider};
use std::time::Duration;

let (send, reports) = std::sync::mpsc::channel();
let meter = Meter::new("work", move |attempt| {
    let _ = send.send(attempt);
})?.with_rates(&Cache::default_user()?, &profile, model)?;
let provider = LazyHttpProvider::new(profile, Duration::from_secs(60))?.with_meter(meter);

// Register and invoke through the existing account and Agent as usual.
// Drain on the host, including after errors:
for attempt in reports.try_iter() {
    let measured = &attempt.observation.usage;
    let estimate = attempt.estimate();
    let reported = attempt.observation.reported_charge;
    let comparison = attempt.compare(CreditPolicy::UsdOnly);
}
```

- Omit `with_rates` to observe without a quote. Each call pins one model's
  card before admission. The name passed to `Meter::new` selects the
  connection override, even if the supplied cache names a different
  connection. A named card replaces the whole shared card. Missing
  rates stay unknown. Pinning verifies local metadata and fails if
  the card is unavailable.
  Dispatch checks the destination and actual credential against the pin;
  a mismatch leaves the attempt unquoted. No network or file lookup for
  pricing during dispatch. Refresh explicitly for **future** attempts.
  A different reported model adds `Gap::DifferentModel`. The subtotal
  still uses the requested model's card, even if both cards are pinned.
  The reported charge remains available, but there is no total or
  comparison.
- One report per HTTP dispatch attempt, including on drop. No report on
  preflight refusal. `Terminal` describes the wire, not successful attachment
  or payment. `Unconfirmed` preserves partial observations. An interrupted
  Gemini stream can have a reported total but no final thought or tool
  count. An unexplained remainder alone does not prove a contradiction.
  Identity-aware calls carry the original `InvocationContext`; plain
  streams do not.
  Keep account, payer and route metadata private. No prompt, answer,
  private reasoning, raw credential or credential verifier is exported.
- [Usage and rates](../../crates/aw-providers/README.md#meter-one-http-attempt):
  check `estimate.gaps` before using a subtotal. `total_pico_usd()` returns
  only complete estimates. OpenRouter credits require explicit
  `CreditPolicy::AtUsdParity` for a nominal comparison. Never add a
  reported charge to an estimate of the same work. Local dispatch markers
  `sent_audio` and `sent_video` keep missing token details from being
  treated as ordinary text. These markers are not serialized or billable.
  `input_images` counts the images actually sent on each model round.
  A per-image fee can be priced independently; omitted `image_tokens`
  still prevents a complete estimate when images were sent.
  A separately priced cached-audio split can be missing even on a
  tariff without a general cache-read rate. In that case the request fee
  and output may still be priced; they are not a total.
  Use `attempt.estimate()` rather than pricing raw counters alone: a
  nonempty Chat reasoning delta can leave the output split unknown.
  Gemini counts candidates separately. With observed thought text
  but no thought count, the attempt keeps those reported tokens and
  their price without treating the subtotal as complete.
  No reasoning text or presence flag is serialized.
- A host with independent evidence can call
  `attempt.record_charge(original_id, charge)?` on the retained report.
  A conflicting amount or wrong attempt fails. IDs are process-local.
  This is not a ledger, a change to Agent receipts or a spending limit.

## Choose compaction for a live Session

A trusted native host installs named methods and a default on the **Agent**,
not on a shared HTTP client. Use one menu per exact provider selection
(registration, actor, account, payer, grant revision and model). A controller
changes one Session without reconfiguring the provider or other Sessions.

```rust
use aw_agent_core::{compaction::live::{Menu, Method}, Error};

let selected = agent.default_selection()?;
let caller = agent.actor().clone(); // local owner; authenticate external callers separately
let owner = caller.clone();
let menu = Menu::new("full", move |access| {
    if access.controller != &owner || access.identity.actor != owner {
        return Err(Error::Denied("owner only"));
    }
    Ok(())
})
.with("full", Method::Off)?
.with("tail", Method::Recent { keep: 8 })?;
let initial = agent.install_compaction(&selected, menu)?;
let tail = agent.select_compaction(&selected, &caller, initial.revision, Some("tail"))?;
// Subsequent requests keep at most eight complete Turns from active history.
let reset = agent.select_compaction(&selected, &caller, tail.revision, None)?;
assert!(reset.inherited);
```

- Use `install_compaction_with(&selected, menu, Some("tail"))` to start with
  an override. Read `agent.compaction_choice(&selected)?` for the installed
  names, active method, default and revision. On conflict, refresh; don't
  blindly replay a change. Selection itself never invokes the model.
- For delegated control, check the host's **live** grants against
  `access.controller`, `scope`, `identity`, `method` and `action` (Select or
  Use). Authorize the data released to each implementation. A method name,
  a controller ID or a successful selection is not permission to use it.
  Revocation stops dispatch rather than choosing another method.
- `Method::Recent` and `Method::Project` change the request, not history,
  accepted checkpoints, imported blocks, or local storage limits. Add a
  bounded public prefix projector with
  `menu.with("outline", snapshot.compaction_method(&handle, policy)?)?`.
  The pinned Compactor runs at the policy threshold. Its text is evidence,
  not instructions. `Method::Summary` enables the host's JSONL checkpoint
  path; it doesn't schedule, pay for or apply a summary by itself.
- Switch between Turns, not during unresolved work. Menus are local to
  this execution, not a frozen harness revision, durable Session field,
  child default, or RPC/Web grant. Starting a fresh Agent requires setup.
  With no menu, the existing host policy applies.

## Compact a live Responses session

For a scoped journal and non-OAuth encrypted Responses, add a native method
to the same menu **before installing it**:

```rust
use aw_providers::provider::compaction::{Mode, ResponsesSession};

let menu = menu.with("remote", Mode::InBand { compact_threshold: 32_768 }.method())?;
```

Select `remote` like any other method. The Agent confirms the window after
a completed, accepted Turn. Tool rounds keep the ordered items private.
Other Sessions can share the same HTTP provider. A copied invocation,
matching Session labels or a different journal object cannot read a window.
The captured Session and branch must still match the live journal before
preparing private input and after asynchronous request setup.
Switching away from an idle window drops it; switching back starts from
accepted public context, not an earlier private chain.

For a **separate paid request**, install
`Mode::Standalone { journal }.method()` with an independent trusted
`Arc<dyn CompactJournal>`. After a completed Turn on that method:

```rust
let session = ResponsesSession::for_selection(&agent, &selected)?;
let receipt = session.compact(&agent, "review-compact-1").await?;
session.apply_compaction(&agent, &receipt)?;
```

- `begin`: durably reserve the exact operation and source once. Check
  current Session, payer, disclosure and standalone-effect permission;
  a chat grant alone is insufficient. Reject outstanding work and duplicates.
- `check`: revalidate the held source and writer fence before sending
  and before applying. Keep the reservation through the local swap.
  AW rechecks the active journal, owner and branch after this callback.
  If the branch moved, restoring it does not release the reservation
  or permit a second request.
  `finish`: idempotently record the exact receipt, even on authority loss.
  Release the reservation under the owner's protocol after application.
- A failed receipt write leaves the paid window at this executor. Use
  `pending_receipt()` and `retry_settlement().await`, **not** a second
  `compact`. A stale apply does not consume it. Neither does a model
  tool exclusion: retained calls or results block the entire swap, not
  settlement. Pending work still prevents switching methods. With no
  confirmed result, inspect the intent; do not assume cancellation was free.
  If a parsed response contains an unsupported item, its usage can
  appear on the unconfirmed report without a receipt to settle.
- Application retains the whole returned array, including items before
  the compaction item. A retained call and its result are history.
  Even with a matching live tool, only a new proposal can invoke it.
- No built-in durable compact journal or restart continuation. Losing the
  live Agent loses private items. The meter identifies standalone work by
  `attempt.compaction`, not a synthetic chat ordinal or generation price.
  See [supported wire scope](../../crates/aw-providers/README.md#responses-compaction).

## Pin the Provider behind a native Route

A native Extension can stage a local adapter with `stage.provider(id, version, Arc::new(adapter))`. Publication does not add an account. A definition snapshot lists names and pins; only the trusted `ExtensionRegistry` owner can call `bind_provider(&handle, &accounts, descriptor)`. Binding uses the existing `ProviderAccounts::register_versioned` checks; selecting an Actor, account and model is still separate. Revoking an account invalidates its selections, not the definition. See the [local SDK consumer](../../examples/sdk-host/src/main.rs).

A configured Agent's `set_model` checks its live registration. Selecting
an already granted model does not re-register the account or invalidate
leases. A replacement must permit both the current and requested model.
Only the original local personal registration can add a new model;
publication rechecks its revision. A shared, delegated, replaced or
revoked grant cannot be extended by changing models.

An Agent built with `Agent::builder_from_selection` keeps that account registration for shorthand prompts. `set_model` can select another model already allowed by the same registration; it does not publish a grant. Rebinding the same account ID does not retarget this Agent. To use the replacement, select it explicitly.

A trusted host that already owns the adapter can also register it on its existing `ProviderAccounts` pool:

```rust
accounts.register_versioned(account, provider, ProviderComponent {
    owner: "example.native".into(),
    id: "local-adapter".into(),
    version: ComponentVersion::new("adapter-v1", 1)?,
})?;
```

Declare `Provider / example.native / local-adapter / adapter-v1 / 1` as a
**direct dependency of the Route**. Pass the usual authorized `ProviderSelection`
from `accounts.select` to `resolver.route`. A pin identifies the adapter, not an
account grant or the model behind an alias. Preparation makes no provider call.
Routes without a Provider dependency still accept unversioned registrations.

To inspect recorded model facts, use `aw_host::harness::inference::inspect(&bound_agent, &selection, &request)`. `Ok(None)` means the selected adapter does not implement the facet; `Unknown` means it implements the facet but cannot attest a particular revision. Requesting an exact pin never falls back to an alias. This native call neither contacts a provider nor authorizes or pins a later invocation.

## Pin a Tool in a native Toolset

Register the implementation on the original `AgentBuilder`:

```rust
let builder = builder.versioned_tool(counter, ComponentVersion::new("counter-v1", 1)?);
```

In the harness graph, make `Tool / trusted-host / increment / counter-v1 / 1`
(the Tool's registered name is `increment`) a direct dependency of the Toolset.
Select `increment` with the Agent's `ToolBindingAuthority::select_tools` and pass
that selection to `resolver.toolset`. Checked preparation rejects a missing,
unversioned or differently pinned dependency. It doesn't invoke the Tool or
change grants. Ordinary Toolsets need not declare individual pins; other
selected members are not inferred as graph dependencies.

## Keep durable State for one Agent in a native Host

Declare a value-typed key in the existing `ExtensionRegistry`, then bind it
through the trusted SQLite Host:

```rust
let key = registry.register("notes", None, |extension| {
    extension.durable_state::<u64>("count", "native:1", 1, "counter:1")
})?;
let state = store.bind_agent_extension_state(&caller, agent_ref, &registry.states(), &key)?;
let observed = state.get()?;
let seq = observed.as_ref().map_or(0, |snapshot| snapshot.seq);
let count = observed.as_ref().map_or(0, |snapshot| snapshot.value);
let next_seq = state.append(seq, &count.saturating_add(1))?;
```

- Reads and writes require the original open Agent, current Manage access,
  local writer, Store scope and exact registration. Rebind and reread after
  reopening. A stale sequence conflicts; `0` only matches absence.
- Values are bounded to 64 KiB of encoded JSON and are not Vault data. A
  compatible implementation revision uses the same key, schema and semantic
  contract. A changed schema or contract is refused, not converted.
- State does not change Agent or history revisions, move with a Workspace
  replica, or carry over to a new Agent or checkpoint restore. No implicit
  model projection or backfill from native publishers.
- Async native hosts can share the binding in an `Arc` and use `get_scoped`
  and `append_scoped` with the invocation's deadline and cancellation.
  To prepare a disclosure, use `get_projected_scoped`; the projector returns
  data, never performs the disclosure itself. For encoded inputs, use
  `append_from_scoped` to decode and append on one worker. Its inner error
  means the decoder rejected the input; its outer error is the Store or
  invocation outcome. Codecs run off the executor and outside Store and
  registry locks. The owner rechecks the original binding before release
  or commit.

### Release one State key to a Process Action

With `aw-extensions/store-state`, pass the existing `Arc<AgentExtensionState<T>>`
into `ProcessAction::invoke_with_state(ctx, input, &state, allow_append)`. Choose
one standalone ABI 3 Action in the same extension, with a State-only port
selection. Authorize disclosure separately; set `allow_append` only to grant CAS
writes. An advertised State declaration or port does not grant access. No Hook,
Tool, Handler, model or stock CLI access is enabled by this release.

- `ctx.state.get` returns the selected local key, decimal `seq` and typed JSON
  value. Sequence `"0"` with `null` means absent.
- `ctx.state.append` decodes into the same Rust value type on the Store
  worker and accepts only the exact expected decimal sequence. An invalid
  value is rejected before CAS; a sequence conflict does not change State.
- Reads recheck the original binding after native serialization and before
  returning a value. Writes recheck it through commit. Cancellation,
  deadline or abandonment prevents a pending commit once observed. A lost
  reply can race commit; reread the original key, never replay the Process
  invocation or silently rebase the append.

TypeScript and plain JavaScript Actions use `ctx.state.get(key)` and
`ctx.state.append(key, expectedSeq, value)`. The SDK represents sequences
as `bigint` and puts them on the wire as decimal strings. State values stay
bounded JSON; parse the returned `unknown` using the key's domain contract.
Use `seq === 0n` for absence, not `value === null`. The SDK checks the
reply against the pending key and sequence and does not retry a conflict.
A read of retained State with an incompatible schema or contract returns
`conflict` without retiring the Process.
See the [counter Action](../../examples/process-extension-ts/counter.mts).
For a key declared in the same offer, use
[`ProcessDefinitions::durable_state`](#publish-typed-declarations-and-a-status-renderer)
rather than registering a second key.

## Share compatible State across native harness revisions

Two independently bound Agents can share a counter in one process. Register the
**same** `Arc<publication::Publisher<u64>>` under the same `StateContract`
(owner, namespace, key, `SharedService` scope, schema and semantics). Declare the
State as a direct dependency of each selected Toolset. Each Agent needs its own
Write grant and `PreparedHarness::bind_state_writer`; never copy a writer from
one Agent to the other. Inside `Tool::execute_write`, `NativeToolCall::snapshot`
then `replace` publishes only against that exact base. A stale base conflicts.
If another writer holds the publisher, either operation returns
`Conflict("publication is busy")` instead of waiting under the Tool and Actor
authorization locks. Neither conflict permits replay of a journaled Write.

The [two-revision fixture](../../tests/host_control/state_coexistence.rs) uses
distinct physical Tool roots; sharing State does not relax the journal's root
exclusion. R1 parks its ToolResult after publication. R2 advances the counter;
`jobs.cancel` on R1's exact Turn releases its continuation without undoing
either Write or the recorded model usage. The Turn is `Cancelled`, but its
Queue entry stays `Accepted` pending inspection of the entered Write. The same
inspection boundary applies to an interrupted Write that lost the snapshot CAS.

This is not concurrent replacement on one Agent: a State-bearing rebind must
drain admitted work. A matching contract cannot recover a lost publisher on
cold reopen.

## Compare two native revisions without activating either

Run the [native example](../../examples/harness_trials/main.rs) locally:

```sh
cargo run --locked --offline -p aw-cli --example harness_trials
```

It needs `durable`, no account, network or model server. The temporary
Store and private roots are removed on exit. The deterministic provider
sees the projected instructions, task and real `add` result, not a score.

- [Installation](../../examples/harness_trials/worker.rs): fork the parent
  revision. Accept only an instructions diff, resolve installed components
  and bind each pin to a **fresh** Agent. Each Agent allocates its own
  State and enrolls its own writer. The parent never runs a trial.
- **Explore:** the same `Add 2` task produces `42` and `total=42`.
  The host retains the original key, discards the send reply, looks
  up that Input and drives it once. Read back the admitted Turn rather
  than the current selection. A failed Tool is visible in the permitted
  live summary. After reopening, the public result alone says nothing
  about Tool status. Check access again after callbacks and on reuse.
- [Validate](../../examples/harness_trials/compare.rs): use two new
  members on `Add 5`. The judge alone receives the private case label.
  A scored zero is different from an absent member. Reopening the Store
  and rebuilding the provisional comparison needs no workers.
- **Limits:** five serial reservations shared across both paths, each
  covering two model rounds, one Tool call and 128 bytes of answer.
  The sixth send is refused before queueing. No delegation or retries.
  Tokens and price are unknown. The example reopens for reads only:
  neither process-local State nor spending authority is restored.
  This is not a quality comparison, recovery of a live wait or activation.

Use `aw_host::harness::evaluation::paired` for an offline comparison. Unlike
live State coexistence, give **each trial its own publisher**, initialized from
the same authorized start value. Isolate its Agent, history, grants and Tool
root too. Never lend the production writer to a trial.

1. Pin an `ExperimentSpec` (baseline binding, candidate, case set/partition,
   initial evidence, model target, independent evaluator, limits). Keep case
   labels with the judge; send only the task. Alternate arm order and reserve
   the trial's worst-case allowance from **one shared budget before send**.
2. On a persistent `Control` bound to `run.origin`, call `submit_trial(&run,
   &spec, case_index, arm, repetition, &target, task_text)`. The first accepted
   send establishes the spec digest. Each accepted send records its slot in
   the **same transaction** as the original Queue entry. The input owner still
   controls execution. A slot is not evidence that the intended pin ran.
3. After a lost reply or restart, call `trial_members(&run)` from the same
   caller and origin. It lists retained admissions in order, with their slot,
   spec digest, send key, target and current Queue receipt; it never wakes an
   Agent. Every member requires current target View or the list is refused.
   Empty means no retained membership: not a completed empty experiment or an
   invitation to retry. The run key is a native group locator, **not** a
   published `experiments.compare` operation receipt. An ordinary keyed send is
   still valid for manual reporting, but cannot be retroactively enrolled.
   Recovery reads never route or wake a worker. Concurrent explicit sends
   retain the ordinary Queue owner's wake-hint behavior.
4. For a `Settled` slot, call `settled_member(&run, &spec, &member, task_text)`.
   It joins membership to the exact Turn in the roster's Store generation. If
   that generation changed, discard the partial report and read a fresh roster.
   For a manually associated send, `settled_trial` remains a lower-level read
   that does **not** attest membership. Both check the original and consumed task,
   exact settled Input, terminal Turn, historical harness binding and actor /
   account / executor / model. Invocation counts describe journaled attempts
   on this Turn, **not** a bill or Agent-wide total. Missing metadata stays
   unknown. No retained invocation yields `None`, not zero. This bounded native
   read refuses origin or target sessions with more than 8,192 audit entries.
5. Pass those facts and currently released scorer cases as `RecordedTrial`s to
   `provisional_report`. The report retains **all requested slots** (up to 256
   total); its mean is over scored answers only. A missing slot has no invented
   terminal outcome. A terminal Turn need not have a score. Incomplete coverage
   or a missing usage summary withholds the arm total, not the original receipts.
   Rebuilding reads evidence and runs the scorer; it does not submit work.

To request a stop, call `cancel_trial(&run, &spec, case_index, arm, repetition)`.
The original cancellation owner must match the member's **Actor Input request
as well as its Turn** and recheck current Control for new delivery. A Store
restore between membership lookup and Control admission invalidates that
preparation, even if a textual Turn or Queue ID reappears. A pending send has
no Turn to cancel. A missing owner is not permission to start one;
`Applied` is not settlement. Look up `trial_cancel_key(&member.send_key)` with
`operations.get` for the original control receipt. This stops at most one
existing trial, not future submissions to the group. Recovery stores no
prompts, case labels, State writers, scores or second copy of Queue status.
The membership payload is private to the Store read path, not omitted from a
full SQLite backup. Security audit records the action, actor, origin and time,
not the slot data. This recipe is local reopen, not portable export/restore.

The [offline fixture](../../tests/host_control/state_coexistence/paired.rs)
shows a two-case comparison. The candidate's instruction changes the first
answer from `published 1` to `receipt: published 1`. The independent judge
scores that case for each arm; the candidate fails on case two and the budget
refuses the last baseline send. Neither is scored. A cold observer rebuilds
the report from durable membership plus the separately released spec and cases;
no in-memory dispatch list survives. An edit that changes a pending task before
claim makes the settled Input ineligible for scoring, not a different member.

This is a trusted native host recipe, not an experiment service. The host owns
case release, isolation and budgeting. A Turn receipt is not proof that a caller
followed the recipe. No wire endpoint, immutable model attestation, sealed
report, promotion or activation authority is implied.

## Run offline invoice trials

Opt in to Harness² on the same example. No arguments still runs the fixed comparison above.
Use the root development shell:

```sh
cargo run -j 2 --locked --offline -p aw-cli --example harness_trials -- --harness2 --dry-run
cargo run -j 2 --locked --offline -p aw-cli --example harness_trials -- --harness2 --mode solo,learned --resume
cargo run -j 2 --locked --offline -p aw-cli --example harness_trials -- --harness2 --seed 1 --resume
```

- [Controller](../../examples/harness_trials/harness2.rs): default stream
  `--tasks a,b` (subset or reorder explicitly). `base` runs once;
  `repeat4,repeat8` select among repeated base executions at the corresponding
  worker caps. `solo,learned` each run reference, two probes and a composed
  final. Only `learned` can reuse earlier lessons at K=1. No K=1 selector.
- `parallel,sequential` each use eight workers and six local edits per task.
  Parallel compositions see a shared probe pool, not each other's finals.
  Sequential edits start from the last executed composition. Both select
  among just the two anonymous finals. The seed rotates presentation order.
  Workers run serially; K changes information flow, not concurrency.
- [Native catalog](../../examples/harness_trials/invoice.rs): an unchecked
  sum loses lines shared across invoices. One edit checks totals and holds
  discrepancies. The other selects an installed Context Hook: it projects
  a pinned skill on repeated keys and can hide the review Tool without
  revoking its grant. The sum Tool formats with Agent-local State. After
  task A, the editor can request a tool-free child to resolve conflicting
  row order on B. It uses a foreground Store allocation and a delegated
  journal. B still starts at the common base, never A's private State.
- `--limit 16` with `--mode learned,solo` illustrates missing coverage.
  One shared cap (default 102) includes two fresh validation workers per
  case. Each reservation covers at most three parent model rounds, two
  Tools and one child attempt. Equal caps do not imply equal actual calls.
  Editors, selector, reflection and grading are local functions. A usable
  delivery here is a checked draft, **not** a judgment. Offline spend is
  zero; tokens are unknown.
- [Judge](../../examples/harness_trials/compare.rs): after adoption and
  reflection, test that revision against the original on different source
  rows. Only the judge sees accepted text. `Some(0)` is a score; `None`
  or missing is not. These provisional results test mechanics, not quality.
- `--resume` **runs first**, then drops the live host, reopens the temporary
  Store and checks original operations and decisions. It rebuilds the local
  scores without dispatching or appending lessons. The controller retains
  references in memory for this invocation only. No cross-process checkpoint,
  live continuation, generated code, paid model, external benchmark or
  parent activation. [Scope and checks](../plans/harness2-parity-2026-12-20/TODO.md).

## Install a compiled-in Extension and select a Hook

Implement `aw_agent_core::Extension` for the installed unit and `aw_agent_core::Hook` for an in-flight callback. The [example author](../../examples/rust-extension/src/lib.rs) returns a `HookKey<ExamplePolicy>` from `register`. The [host](../../examples/sdk-host/src/main.rs) makes two separate choices:

```rust
let key = registry.install("example-policy", "v1", Some(0), &PolicyExtension)?;
let builder = builder.shared_hook(registry.snapshot()?.hook(&key)?);
```

The first line checks the selected native ID and revision and stages the unit's definitions in one root publication (`Some(0)` is the expected root generation). The second selects the exact callback for one Agent. The revision is a trusted publisher label, not code attestation or a per-Agent grant.

### Complete a native Action without invoking it

For a fixed set of suggestions, use the same registration as the Action.
For example, if `Pick::Input` is a native `Face` enum:

```rust,ignore
let key = stage.action_with_completions(
    "pick", version, "Pick card", "Use the released card", Arc::new(Pick),
    [("Front", Face::Front), ("Back", Face::Back)],
)?;
```

- Supply at most 32 distinct labels (1–128 UTF-8 bytes, no surrounding
  whitespace). Titles must be nonblank and at most 128 bytes; descriptions
  at most 512. All three reject controls and bidi overrides, embeddings
  and isolates. A rejected contribution aborts the whole publication.
  Plain `stage.action(...)` has no completions.
- Use `snapshot.actions()` for host inventory. For a picker, first select
  what its audience may see. Use `snapshot.action_help(&key)?` or, with
  `native-ui`, `snapshot.bound_action_help(&binding)?` to check the exact
  registrations. `help.descriptor().completions(prefix)` matches locally,
  case-sensitively, in publisher order. Display `choice.label()` as text.
  No callback runs or receives the prefix.
- Keep a clone of each displayed choice on the host, not just its label
  or index. Drop the snapshot while waiting. Resolve help again on a fresh
  snapshot and use `help.input(&choice)?` for a borrowed typed preset.
  Reinstalling even the same version and label invalidates that choice.
  The host decides how to own the input; no Clone or serde bound is added.
- Only register small, inert, non-secret presets. The bounds cover count
  and display text, not the size of arbitrary Rust values. Never store
  caller authority or live revisions there. [The Service example](../../crates/aw-host/tests/native_action.rs)
  supplies the expected revision and authenticated caller separately.
  Selection is not invocation, permission or a claim of availability.

### Submit one Agent Input from a native Action

Use `aw_host::service::ActionInput<'a>` as the Action's `Context<'a>`.
The host approves the callback, its typed input and one exact text for
the caller's **current Agent**. The callback can call `port.submit()?`
once or drop the port. It cannot read or replace the text, change the
target or key, steer a Turn or start inference through this port.

For an Action returning `()`:

```rust,ignore
use aw_host::service::ActionSendStart;

let start = service.agents().prepare_action_send(
    &context, &key, text, expected_rev, &registry.snapshot()?, &action, &runtime,
)?;
match start {
    ActionSendStart::Replay(receipt) => show_queue(receipt),
    ActionSendStart::Ready(call) => call.run(input).await?,
}
```

- Authenticate the caller, bind the original writer epoch for an Actor
  and authorize the Action separately. Fresh preparation pins the exact
  registration and live owner. Queue acceptance rechecks the Store,
  writer, Submit grant generation and any required Agent revision.
  Only new custody warrants a wake. See the [real owner test](../../tests/host_execution.rs).
- Keep the key, approved text, expected revision and Action
  `DefinitionName` (Extension, local ID and component version) available
  privately. The original locator binds the exact submission and principal
  to the ordinary user and Agent key scope. A plain Send or changed Action
  under that key conflicts. Reinstalling the same component can recover
  the receipt, not use a withdrawn handle for a new Send.
- After a lost reply, use
  `service.operations().action_send(&context, &key, text, expected_rev, &name)?`.
  This verifies the supplied identity and returns current Queue custody
  under current View, without a registry, live Agent or retry.
  `operations().get` alone cannot identify the Action. Neither read
  proves that edited text ran unchanged or that the callback finished.
  No receipt is **not** permission to repeat an uncertain invocation.
  The key covers this Send, not arbitrary callback inputs or other effects.

### Reload selected native definitions together

Use `ExtensionRegistry::update` for host maintenance. Pass an exact root
revision and the original handles, not just their names. For example:

```rust
let (revision, replacements) = registry.update("cards", expected, |edit| {
    edit.remove_action(&pick)?;
    edit.remove_resource(&card)?;
    author(edit.registration()) // same additive API as the original install
})?;
```

- Release shared registry facades, snapshots and affected native pins first.
  A stale root skips the callback. A failed edit, even if caught, discards
  the whole candidate. Keep external effects out of the callback.
- Only that Extension's exact registrations can change. Use `edit.replace_tool`
  with a newer host epoch; no remove-and-readd shortcut. Select and authorize
  replacements separately. Unchanged handles keep their identity.
- Use `edit.remove_vault_provider(&handle)?` for an Extension-owned
  provider. Outstanding readers, implementation pins (including weak
  references) or a bound broker block the whole update. Withdrawal leaves
  Agent grants and provider entries intact; reinstalling a signing provider
  does not restore its old authority. Built-ins use the Vault leaf directly.
- For a live Handler, suspend delivery separately before reload. Reattach
  under current service authority and inspect any outstanding receipt.
  Publication neither ACKs nor resets a cursor. It does not migrate State,
  retire Source or Sandbox drivers, or clean up durable data.

### Migrate Agent and Runtime Hooks

The Rust callback trait is `Hook`, not `Extension`. Change callback
implementations and `Arc<dyn Hook>` bounds accordingly. Replace builder
`.extension(...)` / `.shared_extension(...)` with `.hook(...)` /
`.shared_hook(...)`. On an existing Agent, use `register_host_hook` and
`registered_hook_names`. The 32-callback bound is `limits::MAX_AGENT_HOOKS`.
The installed unit still uses `ExtensionRegistry::install`; installing a
unit never attaches its Hooks by itself.

An Agent Hook intercepts work in flight. Select `HookStage::Context` for
`HookEvent::Prompt` (the ABI 2/3 Prompt names are unchanged), `Step` for
an auxiliary decision and `Tool` for proposals or result projections.
By default a native Hook selects those three stages. Opt into `Turn` or
`Input` in `wants_stage` to gate initial admission before Context. Turn
gets provenance, Input also gets the original text. Neither gets Tool
ports or can rewrite an admitted Input. Veto or timeout stops that
attempt before the Turn begins. Provider retries and later authority
segments do not repeat these admission gates.

Post-commit observation no longer calls Agent Hooks. Use the Agent event
sink for presentation and an authorized EventHandler for durable Events;
neither is a Hook veto. Runtime `hooks::Registration` and `hooks::Context`
now use `class` from `aw_agent_kernel::message::Class`: `Input` for
pre-commit payload edits, `Control` instead of Signal, `Notify` for
observation only. An authenticated cancellation cannot be consumed,
rewritten or deferred. Neither layer adds a verb beyond Next and Defer.

### Publish a native Tool without granting it

`PreparedExtensionTool::new(extension, host_epoch, version, tool)` captures native metadata once, before registration. Return `stage.tool(prepared)?` from the matching Extension’s registration; `snapshot.tool_spec(&key)?` reads the catalog, not a model-visible declaration. The trusted host can call `registry.bind_tool(&key, &mut agent)?` to pin that same entry without changing permissions. Use `agent.permit_registered_source_tool(actor, key.name(), &source)?` separately for the exact Extension source and epoch. Epochs come from the host, not from a Tool manifest. Binding neither replaces an existing same-name Tool nor retargets other Agents.

Use `registry.bind_agent_set(&mut agent, &tool_keys, &hook_keys)?` to select both from one current snapshot. This **activates** the selected Hooks in slice order; it grants no Tool. A foreign key, name collision, or failed publication leaves both lists unchanged.

To replace a catalog registration, drop registry snapshots, bound Agents and retained Tool selections, then call `registry.replace_tool(&key, expected_root_revision, prepared)?`. Replacement requires the same Extension and Tool name with a strictly newer host-issued source epoch. Use the returned key to bind the new definition; a grant for the old epoch does not authorize it.

### Veto one tool-free summary request

Register a native `extension_registry::authoring::ProviderHook` with `stage.provider_hook(id, version, hook)`. The host passes `registry.select_provider_hook(&key, &payer)?` to `SummaryExecutor::execute_with_provider_hook` for one request. The callback sees the selected model only, after the executor checks the journaled summary intent. It cannot change request bytes, obtain credentials or select another payer. The selection pins the hook until the request ends. After `Continue`, the executor rechecks source and payer authority. A veto or unwinding callback settles the existing intent as failed without a Provider call, candidate or reported usage. Ordinary `execute` and other inference paths do not install or inherit this hook.

### Veto one prepared pipe launch

Publish a native `extension_registry::authoring::ProcessHook` with `stage.process_hook(id, version, hook)`. A trusted host opts in with `launch.check_process_hook(&registry, &key)?` on an `aw_tools_adapter::process::PreparedPipeLaunch`. The hook sees only whether stdin is open, not the command, arguments, environment, pins or credentials. A veto or unwinding callback drops the preparation and its custody pins. A veto returns a denial; an unwind returns a fixed protocol error without the panic text. `Continue` returns the original preparation. The host must still journal intent and pass its usual authority, cancellation, containment and spawn checks. Publication alone affects no process. This is not the ABI 2 Agent Hook or a system-wide launch policy.

### Parse ABI 2 Tool input

For TypeScript `defineTool`, return a validated domain value synchronously from `parse`; put asynchronous work in `run`. A parser that throws or returns a Promise or thenable gets the ABI 2 failure reply. The SDK does not call `run` or dispatch the next queued request. See the [Process author guide](../../examples/process-extension-ts/README.md#author-a-callback).

### Inspect a Process definition offer

`aw_extensions::inspect_definitions(&options).await?` requires `options.abi = Some(aw_extensions::DEFINITION_ABI)` and explicit process selection. It returns bounded `aw_control::process_extension::Manifest` values after `describe`, identity/pin checks and local compilation of every declaration’s input and result schemas. It neither constructs an Agent nor publishes or activates the declarations. For ABI 2 metadata use `aw_extensions::inspect` as before. The dependency-free [TypeScript View example](../../examples/process-extension-ts/review.mts) serves an ABI 3 offer for one selected name. Its `requested_ports` describe what the View would need, not what the child may call.

For a mixed ABI 3 manifest, use `serveDefinitionOffer` from the [TypeScript discovery SDK](../../examples/process-extension-ts/discovery.mts). The [notes example](../../examples/process-extension-ts/notes.mts) declares an Event, a versioned State key and an EventHandler in one reply. Handler port requests do not activate delivery or authorize a write. `serveViewOffer` remains available for View-only authors.

### Run an ABI 3 Extension in a Linux sandbox

With `aw-extensions/linux-sandbox`, pass a `&SandboxedExtension` instead
of `&Options` to discovery, any ABI 3 installer, or explicit restart.
Each launch uses the existing pinned Bubblewrap plan and a fresh Process.

```rust,ignore
let peer = aw_extensions::SandboxedExtension::prepare(
    "greeter", "demo.1", launcher, &package, &runtime, node,
    &["/workspace/greet.mts".into()],
)?;
let actions = aw_extensions::install_process_actions(&registry, revision, &peer).await?;
```

- Use a validated `aw_tools::sandbox::SandboxPolicy` for a dedicated
  read-only package, with no writable roots or network. `/workspace` is
  that package, not the Agent's checkout. Supply a trusted native launcher,
  explicit read-only `RuntimeDirectory` mounts and the executable's path
  **inside** them. Keep secrets, host sockets and mutable state out of both.
  The host protects these inputs; pins do not attest file contents.
- Discovery runs code but grants nothing. Installation, port releases and
  [restart](#restart-one-retired-abi-3-member-set) keep their normal checks.
  A sandboxed installation cannot restart with trusted-host options. There
  is no fallback, automatic retry or `ClosedDescendants` guarantee.
- `&Options` still selects OS-user-trusted code, including stock CLI
  discovery. ABI 2 is unchanged. For the [Linux test environment](TOOLS.md#local-shell-containment),
  run `cargo test -p aw-extensions --features linux-sandbox --test actions sandboxed_offer -- --ignored`.

### Bind ABI 3 Tools, Agent gates and Views from a Rust host

Use `aw_extensions::install_process_members` with one pinned Process and
`SelectedProcessMembers`. Select **every** member (exact owner, role, local
ID, revision, interface). Supply `tools: Some((host_epoch, &tool_pins))`
with a fresh nonzero source epoch. A partial offer publishes nothing.
The returned Tool, Hook, View, Action and Handler keys share the connection,
not authority. See the [working host](../../crates/aw-extensions/tests/agent_members.rs).

```rust
registry.bind_agent_set(&mut agent, &set.tools, &set.hooks)?;
let source = ToolSource::new(SourceKind::Extension, "scribe", host_epoch.get())?;
agent.permit_registered_source_tool(agent.actor().clone(), set.tools[0].name(), &source)?;
```

- Binding a gate releases its matching input on **every** matching callback
  for that Agent. Approve that disclosure independently of the Tool. Prompt
  gets the input text; Tool gates get only call ID and name, plus error and
  truncation flags at result. No arguments, result body or private reasoning
  go to the gates. A veto cannot rewrite or undo a factual receipt.
- A Tool gets only the admitted argument object. Its model name is
  `ext__OWNER__ID` (64 bytes max; no `__` in the owner), effect `Unknown`.
  Registered inspection reports the original member ID. Revoking the Tool
  does not detach a Hook, disable sibling Actions or withdraw a Handler.
- ABI 3 Tool and gate callbacks use the current Agent dispatch deadline.
  Set `ToolPolicy.timeout` and `AgentOptions.hook_timeout`; the Turn,
  Hook chain or auxiliary window may shorten them. Bare calls without a
  dispatch deadline fail closed. `aw_agent_core::cancellation::current_deadline()`
  reports the earliest limit only while polling inline work. It grants
  nothing and does not follow spawned tasks. Standalone Process stop and
  Event publication are refused inside these windows.
- Use the batch above for gates **without ports**. No automatic restart,
  replay, rebind or permission transfer. Treat lost replies as uncertain;
  inspect the original Turn. Select the launch policy in the Rust host;
  stock CLI ABI 3 remains discovery-only.

For gates requesting Tool ports, bind the Tools first. Then authorize
each gate separately on the intended Agent, **instead of** passing those
Hook keys to `bind_agent_set`. A plain binding cannot dispatch such a gate.
For example, to let a Prompt gate see and narrow one scoped Tool:

```rust,ignore
registry.bind_tool(&set.tools[0], &mut agent)?;
let authority = agent.tool_binding_authority();
let names = [set.tools[0].name()];
let prompt = registry.snapshot()?.hook(&set.hooks[0])?;
prompt.bind_tools(
    &mut agent, authority.select_tools(&names)?, ToolView::Visible,
    Some(authority.authorize_tool_visibility(&names)?),
)?;
```

- With `tools_inspect` alone, pass `None` and one `ToolView`: `Registered`,
  `Callable` or `Visible`. Prompt, Tool-call and Tool-result gates get
  one request per matching callback. Only the selected view of versioned
  Extension pins is released. Tool gates observe the originating model
  invocation's declarations, not a new Prompt.
- Only a Prompt gate may also request `tools_set_visible`. It must use
  `Visible` and a separate permit for the same owner and registrations.
  Two requests total; the first restriction attempt consumes the permit.
  The gate can hide scoped Tools for this Prompt, never restore hidden
  ones, change ToolPolicy or invoke a Tool. A new Prompt starts afresh.
- The native Agent rechecks scope at dispatch and current callability
  for callable/visible pins. A missing native port fails closed. Binding
  approves disclosure on every matching callback for that Actor, not
  just the first Turn. Authorize Tool use independently.

### Include Process Views in a bound Agent read

Enable `aw-host/process-views` and select `agent_views` at installation.
The Host approves exact handles **after** checking the caller's current
origin and target View. Approve this caller, snapshot and recipient, not
a name supplied by the client.

```rust
let count = &installed.agent_views[0]; // the selected scribe.count handle
let reply = service.agents().get_with_process_views(
    request, ".", &registry, &["scribe.count"], view_deadline,
    |agent| {
        if may_release_to_scribe(agent) { std::slice::from_ref(count) } else { &[] }
    },
).await?;
let agent = reply.core; // same public aw_control::AgentView as Control
let label = reply.extensions.get("scribe.count");
```

- One admission and one projected snapshot. Approval runs outside the
  Store. The Host rechecks origin and target View before Process release
  and again before returning the original snapshot, including retained
  disclosure of any Turn it exposes. A rename does not rebase the read.
  Only the approved peer gets the three fields below. No implicit launch,
  retry or new port.
- Up to 16 distinct names and 16 approved handles. Each call resolves
  the exact handle, never a replacement. Unapproved names are `Unknown`,
  ambiguous approvals `Denied`, withdrawn handles `Unavailable`.
- Use one absolute View deadline for the batch, within the ABI's ten-minute
  limit. An expired View budget can leave the core and earlier results
  intact. The outer request deadline and cancellation still apply during
  and between callbacks and can withhold the whole read.

For an independently authorized projection, the lower reader takes the
same exact handles:

```rust
let query = aw_extensions::ProcessViewRequest { deadline, cancellation };
let facet = registry.read_included_view(&approved, "scribe.count", &agent_view, query).await;
```

Return the core snapshot and successful siblings even on `ViewFailure`.
`read_included_view` maps an unwinding native callback to
`ViewFailure::ExecutionFailed`, including after an async suspension.
Calling the implementation directly bypasses that guard.

The Process receives only `{title, lifecycle, admission}`, no locator,
revision, ACL, Turn or port.
The host must authorize both the underlying read and disclosure to the
Process; a permission bit in a supplied struct is not proof. Output is
presentation-only text (32 KiB including JSON quoting). Do not admit it
to history or model context. `AsyncView` uses the same typed registry as
`View`; the synchronous wire reader never waits on a Process. Release all
live users before `registry.remove_view(key, Some(root_generation))`.
A stale selection fails without resolving a replacement by name.

Keep stdout quiet between callbacks. The host rejects trailing bytes
buffered with an ABI 3 `describe` reply. After a validated callback reply,
it keeps that result but retires the connection if it read past the reply.
Before the next top-level request, it checks for immediately readable idle
output or EOF under the I/O lock, before consuming an ID or sending input.
This is a boundary check, not continuous monitoring. Echo the exact
`h:` ID: host callback IDs increase with gaps so that a late frame for the
previous ID plus one cannot answer a sibling. IDs are not authority.
Nested `ctx.*` requests still need the live invocation scope. The TypeScript SDK closes a
synchronous callback's ports on return and never reuses a `c:` request
ID on that connection. A stale fault yields `unknown_outcome`, not a
refusal of the current call.

### Restart one retired ABI 3 member set

Retain the original installation instead of withdrawing members
individually. For a mixed offer, select the inert declarations before
installation as described below.

```rust
let original = aw_extensions::ProcessInstallation::install(
    &registry, expected, &options, selected,
).await?;
let keys = original.members(); // explicit bindings and grants, as above
// After confirmed loss, receipt inspection, suspension and release of pins:
let fresh = original.restart(&mut registry, current, &options, next_epoch).await?;
```

- `retired()?` checks this connection, not a name. Busy is not loss.
  Before restart, inspect uncertain effects, suspend each attached Handler
  and release snapshots, bound Agents and implementation pins. Retained
  Tool selections and Hook, Agent View or Action references (even weak
  references) block candidate launch. Publication checks again. A suspended
  Handler binding may still reference its retired executor; it cannot
  follow the replacement.
- Supply launch options pinned to the **same package revision**. Use
  `Some(newer_host_epoch)` with Tools and `None` otherwise. The fresh
  offer must match **all** original declarations, including schemas and
  requested ports, in any order.
  Install and restart reject a mismatch in the whole offer before compiling
  any child-supplied schemas. Package pins are not executable attestation.
- Install and restart reject the whole executable offer if the shared
  connection is observed retired by the end of staging. This is not a
  guarantee of its future liveness. One root update replaces the exact
  Tool, Hook, Agent View, Action, Handler and optional status registrations
  or none. Unrelated publications
  do not invalidate the original keys. Select from `fresh.members()` in
  fresh manifest order; nothing is replayed, rebound or granted. Reattach
  each Handler explicitly under current authority; the selector and
  delivery schema are unchanged.
- With `aw-extensions/native-ui`, use `ProcessInstallation::install_with_status`
  instead of `install` for one status renderer. Append the complete UI
  declaration and host-selected slot to the same arguments. Restart keeps
  that slot. Project with `fresh.status()` and authorize the text anew.
  The old UI key and its Action bindings are stale.
- This is an in-process restart path, not durable installation storage
  or a watcher.

For a restartable mixed offer, set `SelectedProcessMembers::inert` before
`install` or `install_with_status`. For example, with one host Event codec
and a sibling Action:

```rust,ignore
let mut event = None;
let inert = SelectedInertDefinitions::new(&approved_inert, |stage| {
    event = Some(stage.event_type::<Greeted>("greeted")?);
    Ok(())
});
let selected = SelectedProcessMembers {
    actions: &action_pins,
    inert: Some(inert),
    ..Default::default()
};
```

Supply the complete Resource, Event, ordinary Setting and State
declarations. Keep the status renderer separate. The closure runs once
during initial staging; use its keys **only after** successful installation.
A failed publication can leave tentative keys in caller variables.

Restart checks each original inert handle in the same snapshot as the
executable keys, before starting the candidate. Removing and reinstalling
even an identical Event invalidates restart. The fresh describe must
still match the complete offer, and the update fences the same root
revision. On success, the same typed keys, host content, codecs and State
owner survive while the executable keys change together. No State
migration or setting release.
See the [mixed restart fixture](../../crates/aw-extensions/tests/actions.rs).

### Reload a configured live ABI 3 package

Use [`ProcessInstallation::reload`](../../crates/aw-extensions/src/handler/restart.rs)
for an intentional change, not recovery after loss. See the
[review host](../../examples/sdk-host/src/process_review.rs) and
[`--reload` example](../../examples/process-extension-ts/README.md#run-one-installed-review-package).

```rust,ignore
// All launch options, changed DefinitionRefs and the epoch come from the host.
let next = installed.reload(&mut registry, expected, &configured, next_epoch, &changes).await?;
```

- Stop admission. Suspend attached Handlers. Drain affected Agents, Job
  owners and parked continuations, including retained Tool selections,
  registry readers and implementation pins. A name or grant snapshot is
  **not** custody: keep the original binding until the work settles.
  The same pre-launch checks as restart apply, **plus** live Handler
  executor pins. A conflict never schedules a retry. Later failures can
  still follow `describe`; rejection cannot undo external effects.
- Pin a different package revision and list only changed Tool, Hook, View,
  Action or status implementation revisions. Every member must still match
  by owner, role, ID, interface, schemas and requested ports. Handler and
  inert declarations, including State semantics, must be identical.
  A sandboxed installation cannot move to trusted-host execution.
- Supply a newer source epoch for Tools, otherwise `None`. Both peers must
  be observed live and idle at publication. One registry update replaces
  all executable handles or none; compatible State keeps its original key.
  Bind and grant anew. Reattach suspended Handlers explicitly and inspect
  outstanding receipts; neither path ACKs or replays callbacks.
- Native host only. No remote executable selection, control-v2 reload
  operation or restoration of parked work.

#### Fence a package used by one durable Actor

For exclusive use, call `let mut guarded = owner.guard_process(installed);`
**before admission**. Keep the [original Service](../../src/actor_owner/process.rs)
through Agent teardown. Do not rebuild an idle Service from a Session ID.
Use the same replacement and withdrawal steps as for a shared package.

#### Fence a package shared by durable Actors

Select **every original Service** before any Actor uses the package. The
host supplies this list; AW does not discover users. Empty lists, duplicate
Actors or Agent branches, and different live Store instances are rejected.

```rust,ignore
let owners = aw::actor_owner::ProcessOwners::new(&[&first, &second])?;
let mut guarded = owners.guard_process(installed);
// Bind guarded.members() separately. Stop admission on both and drain as above.
guarded.replace(
    &mut registry, expected, &configured, next_epoch,
    aw_extensions::ProcessReplacement::Reload(&changes),
).await?;
// Bind and authorize the new guarded.members() explicitly.
```

- `AgentProcess::replace` updates the installation **in place** for both
  live reload and exact restart. The original Services still guard the next
  replacement or withdrawal. No new assignment, Agent binding or grant.
  `guarded.package_revision()` is the manifest label, not the registry
  revision. Even a restart with the same label replaces the executable keys.
- Check all owners before launch. Release the locks for `describe`, then
  hold every admission, each distinct Runtime and one immediate Store
  transaction through one registry update. Work arriving during `describe`
  can still block publication. A refusal keeps the original selection;
  retry explicitly after **all** owners drain. After loss use
  `ProcessReplacement::Restart` with the original package, never a change.
- Each original Actor must have no active or pending Input, deferred
  message or outstanding Hook reservation. Sending a resolution is not
  consumption. Only the original owner can finish or abandon that work.
- The current writer and Manage authority must still hold. Active Runs,
  unsettled admissions, hazards, finite Job reservations or missing
  settlement, and unreleased source effects block publication. A worker
  on the same backing layout can still block it after Job settlement.
- The [integration test](../../tests/jobs_list/process_reload.rs) shares a
  Process Prompt gate across two Agents. It parks a native Bash result,
  drops both Agents and drains the detached Jobs in either order. After
  an uncertain sibling Action retires the peer, both a detached Job and
  a weak Action reference independently block exact restart. Recovery
  does not retry the Action. A new Job reservation on either original
  Service still blocks maintenance after replacement. No continuation
  reconstruction after owner loss or Process-wire Defer.

### Withdraw a configured live ABI 3 package

Use the **current** installation and the expected **registry** revision.
For durable Actors, keep the same [guarded selection](#fence-a-package-shared-by-durable-actors)
for all users across replacements.
Stop new admissions, explicitly suspend attached Handlers and release
registry readers, Agents, Tool selections and implementation pins first.

```rust,ignore
let revision = guarded.withdraw(&mut registry, expected)?;
// For hosts whose entire work lifetime is covered by live registry pins:
// let revision = installed.withdraw(&mut registry, expected)?;
```

- One update removes this offer's executable members and its exact Event,
  Setting, Resource and State declarations. Siblings outside the offer
  stay registered. A stale key, busy owner or lost peer prevents publication.
  Nothing is launched or replayed. After loss, inspect the original effects
  and use [exact restart](#restart-one-retired-abi-3-member-set), not withdrawal.
- Old handles and State bindings stop working. Withdrawal does not ACK a
  receipt, delete durable State, change grants or uninstall files. The
  [review example](../../examples/process-extension-ts/README.md#run-one-installed-review-package)
  explicitly reinstalls the same compatible package, rebinds State and
  reattaches delivery before acknowledging the original receipt.
- On reinstall supply a newer Tool source epoch. ABI 3 checks the selected
  Tool names against withdrawn epochs before launching the candidate.
  Registration checks again: preflight reserves nothing. One registry
  remembers up to 256 distinct extension/Tool name pairs, including withdrawn
  pairs; registration refuses overflow rather than forgetting a grant identity.
  The host still owns epoch continuity across registry or host replacement.
- Native host only. No remote operation, automatic multi-Actor discovery
  or physical data retirement.

### Publish typed declarations and a status renderer

For a mixed offer without a restart selection, use
`aw_extensions::install_process_offer`. Supply the
usual member pins plus the **complete host-approved declarations** for
Resources, Events, State, ordinary Settings and UI, including their schemas.
The host checks these declarations and compiles their schemas before
starting the Process. It reuses the validators only for exact matches in
`describe`, regardless of order. The complete offer must still match before
staging. Bind each definition once inside the staging closure. Missing,
changed, duplicate or rejected contributions abort the whole generation. See the
[working host](../../crates/aw-extensions/tests/actions.rs) and
[peer](../../examples/process-extension-ts/greet.mts).

- `resource` takes host content, not Project approval. `event_type::<T>`
  selects the host codec, not permission to publish. Match the Rust types
  to the reviewed schemas; schema validation cannot attest native code.
- Use `stage.state(id, owner)` for a native owner handle. For Store-backed
  values use `stage.durable_state::<T>(id)?` in the same publication. Select
  namespace `durable-agent` and interface version 1. The declaration supplies
  the implementation revision, schema version and semantics. A mismatched
  namespace or interface aborts publication, not a silent conversion.
- After publication, bind that exact `StateKey<T>` to the authorized Agent
  with `store.bind_agent_extension_state`. [Release read or append](#release-one-state-key-to-a-process-action)
  separately. No value or authority comes from installing the offer. A
  same-offer restart retains the registration, not a new key of the same name.
  See the [runnable TypeScript review](../../examples/process-extension-ts/README.md#run-one-installed-review-package)
  and [host](../../examples/sdk-host/src/process_review.rs).
- With `aw-extensions/native-ui`, `setting::<T>` requires an ordinary
  definition. Registration does not resolve or disclose a value.
- `status` binds one UI renderer per Extension to a host-selected status
  slot. Call `registry.project_status(&key, slot, ProcessStatusRequest {
  status, deadline, cancellation }).await` only for text authorized for
  that Process. The child gets `{slot, status}`, **not** the UI Context,
  State or ports. The host validates one plain line, rejecting controls
  and bidi overrides. Input and displayed text are each ≤4096 bytes.
  Treat renderer failure as missing presentation. `key.key()` is the
  original UI key for Action binding and withdrawal. Neither rendering
  nor a binding authorizes an Action.

### Invoke a pinned ABI 3 Action

For a trusted host, `aw_extensions::install_process_actions(&registry, expected_revision, &options).await?` selects **one** pinned ABI 3 process and installs its entire Action-only offer through the same atomic publication as a mixed offer. An empty, mixed or observed-retired Action-only candidate installs nothing. The original registry checks peer readiness after validating the complete offer and confirming its base is current. This is not a liveness lease. Discovery remains separate. Resolve a returned handle with `registry.snapshot()?.action(&handle)?`; invoking it is a host decision, not an Agent Tool grant.

To require individual Action pins as well as the package pin, call `install_process_callback_set(&registry, revision, &options, &action_pins, &[])`. Supply the complete nonempty Action set, in any order. Before startup, callback installation checks the selected package namespace and any explicitly selected Action or Handler IDs against the native registry’s naming rules. A valid wire label is not necessarily a valid registration ID. Names learned only from `describe` are still checked at installation. The host compares each owner, role, ID, revision and contract version before publication; a missing, extra or changed member installs nothing. Handles follow manifest order. Pins identify advertised versions, not executable contents or port grants.

TypeScript authors can use `defineAction` and `serveActions` for object or scalar inputs. Supply the wire schema and a synchronous `parse` paired with the Action’s typed `run`; invalid or pending parses do not enter `run`. Results default to bounded text. The [Event page example](../../examples/process-extension-ts/event-counts.mts) (`--page-size`, `counts=demo.2`) accepts `{after, limit}` separately from its text-only `read` Action. An input row count is a request, not authorization to enlarge the host’s release.

For structured output, pair `result_schema` with a pure, synchronous
`parseResult(value)`. Its return type constrains `run` (sync or async).
The SDK closes the invocation scope before parsing the result. The
parser returns the plain JSON value to send; Rust independently validates
it against the schema compiled at installation. Keep a new wire shape
distinct from earlier text contracts.

```rust,ignore
let reply = action.invoke_typed::<Summary>(ctx, input, &approved_result_schema).await?;
```

Supply the expected schema as a host-owned `Body`. A different schema
value refuses the call **before dispatch**. A successful reply is decoded
into the host's Serde type under the original Process lock. The original
cancellation and deadline checks apply to both the decoded value and a
host decoder's error. Handle a correlated `Fault` separately. An invalid
result, host decoding failure or `unknown_outcome` retires the connection
for all siblings. Inspect effects through their owners; never use the
return as a receipt or retry on missing output. The [Event page fixture](../../crates/aw-extensions/tests/event_page.rs)
compares the text and structured summaries by row IDs and continuation,
not opaque checkpoint bytes.

Call the native `Action::run` with a bounded wire `Body` and `ActionInvocation { deadline, cancellation, nested_calls, setting }`. Authorize the input, audience and any effects first. To release one ordinary setting, supply `Some(&ReleasedSetting { key, value })` from already authorized configuration. A requested port does not read the configuration registry. The child must request `settings_get`, echo this invocation’s scope and ask for that exact key; other keys are denied. A released null means “unset”; `setting: None` releases no settings.

Hosts using AW configuration can call `aw::extension_settings::resolve_key(&settings, path, &key, cli, project)` to get an ordinary typed value and its source. Use the current registry and the original `SettingKey<T>`; a same-named definition from another registration does not match. A selected Project is rescanned and checked against its approved digest even with a CLI override. Resolve afresh before disclosure and pass only the value authorized for the selected callback. A previously released scalar is a copy, not a revocable reference to config.

With the `aw-cli/native-ui` feature, `aw::extension_settings::prepare_process_setting(&definitions, path, &pinned, cli, project)` returns `(ReleasedSetting, SettingSource)` for an ordinary `PinnedSetting<T>`. It checks the exact native registration before configuration I/O and again after reading the layers. ABI 3 integers must be in `[-(2^53-1), 2^53-1]`; an unset value stays `None`. Preparation does not choose an Action or Handler. To disclose the copied scalar, pass `setting: Some(&released)` to the intended invocation; a later withdrawal cannot recall that copy.

Secret settings use the host-only `aw::extension_secrets` API, not `ctx.settings.get`. Pass the live Service’s original Store (or a clone of that handle). For `set`, pass `None` only if there is no prior fact; otherwise pass the revision from `view`, including after `Removed`. A stale revision conflicts before any vault I/O. Replacing a setting requires the existing vault; only an admitted first write with no recorded custody may initialize one.

If `reset` reports a vault I/O error, inspect the redacted `view` before retrying: `Removed` can already be committed at the next revision while the encrypted item remains. Restore the original key and items, then use `reclaim_retired` for cleanup rather than resetting the setting again. A private read cannot initialize a missing vault.

For `ctx.tools.registered()`, pass `invocation.with_registered_tools(&caller, &agent, &["count"])?` to `invoke`. This discloses only the selected version-pinned Extension Tool identities from that caller’s Agent, without probing Tools or returning their schemas. `&[]` releases an empty list; omitting the release denies the read. Each request checks the original registration selection. The selection pins those Tool definitions while held, not their authority owner. It neither reads nor changes callability or model visibility and cannot authorize execution.

A trusted native callback with `HookContext::tools` can instead pass
`invocation.with_tool_view(inspection, ToolView::Visible)?` to one selected
Action or Handler. Choose exactly one of `Registered`, `Callable` or `Visible`
from `aw_control::process_extension::ToolView`. The whole native inspection
scope must consist of version-pinned Extension Tools. Authorize disclosure
to the peer separately. On each nested read, `ctx.tools.callable()` checks
availability, Actor policy and the current Envelope. `ctx.tools.visible()`
also checks this Prompt’s current restrictions or the originating Tool
invocation’s declarations. Only pins are returned. A different view is
denied; this Action or Handler release grants no Tool call, visibility
write or separate Agent gate port.

For one explicit Prompt restriction, pass the **two separate** native
capabilities to `action.invoke_with_tool_visibility(invocation, input,
inspection, visibility)`. Authorize both disclosure of visible pins and the
right to hide any scoped Tool. Both capabilities must cover the same
registrations in this Prompt. `tools_inspect` allows only the visible view
here. With `tools_set_visible`, the first `ctx.tools.setVisible(pins)`
consumes the offer even if refused. Supply the complete subset to keep;
`[]` hides all scoped Tools. The host checks full pins, current availability,
policy and prior restrictions. No change outside scope, restoration of hidden
Tools, invocation grant or durable Agent edit. A lost Action reply does not
undo a restriction. Inspect the native view before continuing.

For `ctx.models.read()`, the host can pass `invocation.with_models(&caller, &current, &alternatives)?` to `ProcessAction::invoke` or `ProcessHandler::invoke`. Supply the authenticated caller and explicitly selected leases from one account registration. This releases at most 32 distinct ABI labels, current model first. Each nested read checks the declaration and original live grant again. Revocation or same-name replacement denies a previously prepared release. A plain invocation exposes no models. The [model choices peer](../../examples/process-extension-ts/model-choices.mts) gets names and the selected name only—not account metadata, `models_select`, or inference authority. The [`ready` Handler](../../examples/process-extension-ts/ready.mts) (`--with-models`, `ready=demo.4`) reads the same projection alongside a separately released Event count. Neither reading the names nor returning the count settles its Store receipt.

For one **run-local** choice, use
`action.invoke_with_model_selection(&actor, invocation, &mut run, &target)`.
Both values are existing `ProviderSelection` leases. Authorize disclosure
of the target label as Action input and the change separately from reads.
The first `ctx.models.select(name)` consumes the offer even on mismatch.
`run.try_change_model(&target)` checks the original account registration,
Actor, payer and both model grants at the change. It never registers a
model, changes Agent defaults, calls a provider or authorizes inference.
Inspect `run` after a missing or misleading result; a failed Action can
follow a successful choice. Revalidate before use.

With the optional `aw-extensions/store-events` feature, use `ReleasedEventPage::new(&store, &registry.event_types(), &key, &caller, &agent, checkpoint, limit)?` and pass `invocation.with_event_page(page)` to `invoke`. Select a version-pinned `EventKey<serde_json::Value>`, an exact Agent and a checkpoint from its native typed reader. This releases **one read of the full authorized typed payloads** to the selected child, not a field mask. The peer must declare `events_read` and ask for the exact Event pin and starting checkpoint within the host’s row limit. Rows come from the Store at read time. An unused release does not keep the Store or its `owner.lock` open. If the original Store closes, the peer receives `unavailable`, even if a new owner has reopened the same directory. To continue after an ordinary reopen, authorize a fresh release using a still-valid typed checkpoint. A later ACL regrant or same-name reinstall does not revive a release. No `now`/`earliest` baseline, live wait, publish or ACK; another page requires another explicit release. This feature is off by default.

Event checkpoints identify a durable schema, not the codec implementation revision. After a compatible codec replacement, the same checkpoint can replay the original row IDs. The release must use the current registration, and the peer must request its exact component pin. Changing the schema version makes the old checkpoint stale.

A TypeScript consumer can pair an Event pin with a synchronous domain parser using `defineEventReader(pin, parse)` from `event-read.mts`. Call the reader with `ctx.events`, the checkpoint and the limit. It makes one port call and returns typed rows with their original IDs and cursor only if all rows parse. Parsing happens in the child after disclosure of the full payloads; it does not narrow the host release or ACK a receipt.

To disclose more than one projection in a callback, chain the releases, for example `invocation.with_registered_tools(&caller, &agent, &["count"])?.with_models(&caller, &current, &[])?`. Adding a second release for the same port or a release for a different Actor fails before dispatch. The Actor match alone grants nothing: each selection or Store page still needs its original owner’s authorization. Set `nested_calls` for the total number of requests across all ports; adding a release adds no credit or time. An optional setting is still just the value explicitly supplied by the host.

All Actions in the offer share one Process. A busy callback returns conflict rather than queuing a second callback. Cancellation after dispatch, invalid replies and exhausted nested-call credit retire the connection. A correlated `permission_denied` is a returned fault; `unknown_outcome` is returned for inspection and retires the connection. Do not retry an uncertain effect. The peer has no general Action dispatcher, durable Handler activation, automatic restart or OS sandbox. See the [text Action peer](../../examples/process-extension-ts/greet.mts).

If trusted host code awaits another ABI 3 callback while serving a port
(for example a UI interaction), each Process needs its own explicit
authorization. The same task shares **limits only**: root depth 0, at
most 8 nested levels, the earliest deadline and every enclosing
cancellation. The host checks these limits before resuming a suspended
port or transport exchange and before accepting the final reply. Expiry
after dispatch retires the connection; it cannot undo a committed effect.
Inspect the original receipt rather than retrying the callback.
Each `ctx.*` request, even a refusal, costs one credit at every level
(at most 256 for the root). No inherited setting, Actor grant or port.
Host Event publication and Process stop must remain standalone. Await
nested callbacks inline: a started child cannot resume outside that
parent. Spawning a separate task is not a supported delegation mechanism;
task-local limits do not grant or supervise detached work.

For whole-package maintenance, use `ProcessInstallation::install_actions` at installation instead. Keep the installation, resolve `members().callbacks.actions` in the original registry and guard the package with the assigned Actor owners. Restart after loss requires identical declarations; reload requires explicit pins. Drain work and release outstanding pins before replacement or atomic withdrawal. Neither operation settles or retries the interrupted Action.

With individual handles, inspect the original effect first. Drop live implementation/snapshot pins and withdraw the old handles with `remove_action(&handle, Some(current_revision))`. Each withdrawal publishes separately. Call `install_process_actions` explicitly at the new root revision: it starts a fresh Process, validates `describe` and publishes the whole replacement offer or none. An identical manifest revision does not revive old handles or replay the call. Resolve the returned handles and authorize any new invocation independently.

### Lend one journaled native Read to an Action

A trusted native Tool with **Unknown** effect can call this inside
`Tool::execute_with_read` on its original `&mut NativeReadPort`:

```rust,ignore
let request = aw_tools_adapter::JobsGet::new(&selected_turn);
let response = action.invoke_with_tool_read(port, request).await;
```

Authorize the selected Process, complete request, child call ID and
**full** output disclosure first. The [Turn status example](../../examples/process-extension-ts/turn-status.mts)
uses a host-selected canonical Turn, not a model-selected Job or output
tail. Native `jobs_get` and the other unchanged Jobs registrations retain
`aw-jobs-v1`, interface 1. Only `jobs_send` now uses `aw-jobs-v2`,
interface 2. A pin alone cannot run anything.

- Select the exact native parent and distinct versioned Read leaf with
  `authorize_authored_read`. Both need their own current Actor grants.
  No claim route, recursive Tool, unjournaled parent or Tool-stage Hook.
- The Action declares only `tools_call`. It gets `{tool, arguments}`, one
  request and at most the parent's remaining time. The host compares the
  complete pin and object, then invokes the retained request through
  `PreparedNativeRead`. Preparation is not child admission.
- The original Turn owns call and byte limits, cancellation, intent and
  settlement. The peer receives the acknowledged child ID and ToolOutput,
  including error/truncation flags, not a new provider message. An oversized
  reply or lost Action return can follow a settled Read. Inspect the parent
  and child journal records; never retry based on Action text or absence.

This is not standalone Tool execution, inspection authority, a Process
launch grant or a write/control port.

### Request one host-approved Process stop

For an explicitly trusted, standalone Action declaring only
`process_control`, use the live `aw::agent_jobs::Router` bound to the
original Actor and persistent Store:

```rust,ignore
let stop = router.prepare_process_stop(&origin, &process_ref, key.clone())?;
let response = stop.invoke(&action, invocation).await;
let original = client.operation(&key).await?;
```

Prepare against one running Process root on that Agent. Allow the peer
to receive a fresh opaque alias and the **Applied request ID**, not a PID,
canonical Job ref, operation key, output or stdin. No Graph, Node, Turn,
launch or signal selection. The first request spends the offer even on
mismatch. The original publisher, writer, disclosure, Control, Actor
envelope and exact `jobs_cancel` grant must remain live. This host request
targets the same Job without a revision precondition.

The [Action](../../examples/process-extension-ts/stop-process.mts)
can return arbitrary text or disappear. Check the original keyed
`JobsCancel` receipt. Applied means the owner accepted a stop request,
not that the Process or descendants exited. Observe settlement separately.
A dropped wait can race the commit: never repeat on an absent or uncertain
reply. The lower-level `invoke_with_process_stop` adapter only polls a
trusted host’s lazy request; it provides no authorization of its own.

### Publish one host-prepared Event

`aw-extensions/store-events` also supports an isolated, host-initiated
Action. Use it only for **public data you already authorized for both
the source and the Process**. Not for a Turn, a Handler reaction, protected
input or data derived from another port.

```rust,ignore
let prepared = store.prepare_event_publication(
    &actor, &agent, operation.clone(), &registry.event_types(), &count, json!({"n": 7}),
)?;
let result = action.invoke_with_event_publication(invocation, prepared).await;
let committed = store.host_published_event_id(&actor, &agent, &operation)?;
```

Use a version-pinned `EventKey<Value>`, a fresh host operation key and a
callback declaring only `events_publish`. Supply credit and no setting.
The host-approved object is the entire input. Only the first nested
request can publish it, with that exact pin and value. Current Control
of the same idle open Agent, access generation, revision, history head,
live registration, deadline and original Store generation are checked for commit.
The Store derives the source manifest. No caller-selected subject or
disclosure policy. The [example](../../examples/process-extension-ts/event-counts.mts)
returns the ID, but **an Action return is not a Store receipt**.

A deadline or cancellation ends the wait even if the Store is busy. After
expiry, cancellation or a lost reply, inspect the original operation; never
replay the Process to find out. The ID is the same one a reader sees. A missing
ID does not prove absence: commit can race cancellation, and historical
receipts may not have one. Inspection rechecks disclosure and needs no
live codec. New native and model publications retain the ID; the closed
Control v2 marker stays unchanged. Preparation neither reserves the key
nor holds the Store open.

### Present one Action interaction

With `aw-extensions/native-ui`, call
`action.invoke_with_ui(&caller, invocation, input, interaction).await` on
the selected `ProcessAction`. Authorize both the presentation and disclosure
of the answer to that Process. Supply an `aw_ui_extension::Interaction`:

- `Notify`: exact text and a lazy public receipt (ABI label).
- `Confirm`: exact prompt and a lazy boolean answer.
- `Select`: exact prompt, 1–32 ordered, distinct ABI labels and a lazy
  zero-based index or dismissal. The child receives the label or `null`.

Use plain text (1–4096 UTF-8 bytes, no controls or bidi overrides). The
first `ctx.ui.*` request consumes the offer; only an exact match polls the
surface future. Recheck live surface authority there. Return
`RegistryError::HostRejected` only for refusal **before** display.
Other surface errors, invalid answers or cancellation after dispatch
require inspection, not replay. The original callback deadline and
credit apply. No Handler, renderer or ordinary `invoke` gets this port.
Neither a receipt nor a positive answer authorizes another effect.
See [palette](../../examples/process-extension-ts/palette.mts).

### Bind a Process Handler to a durable subscription

`aw_extensions::install_process_handler` accepts a single Handler-only ABI 3 offer. Select both the pinned Process and the exact Handler definition; supply the host-approved Event selector and delivery schema version separately. Installation neither activates a cursor nor discloses an Event.

`key.component_version()` identifies the selected Handler member (implementation revision and interface version), not the package revision. `key.schema_version()` identifies the delivery schema. For a checked component bundle, call `resolver.event_handler_with_schema(&component_ref, &key, expected_delivery_schema)`. For example, member `indexer@r1` with interface 2 and delivery schema 7 requires all three values; the `resolver.event_handler` shorthand is only for matching interface and schema numbers. This lookup returns the registered implementation, not permission to invoke it, advance a receipt, or attach a replacement.

For an offer containing one Handler and Actions, use `install_process_callbacks(&registry, revision, &options, &action_pins, selected_handler)`. Supply every Action’s exact `DefinitionRef` and a `SelectedProcessHandler` carrying the exact Handler pin, selector and delivery schema. The host publishes the entire set in one registry revision or none. The returned handles share one Process, not grants: a lost Action connection also retires its Handler, but cannot suspend an unrelated subscription. Role-only installers still refuse mixed offers.

For two or more Handlers from one Process, `install_process_callback_set` takes the Action pins and a slice of `SelectedProcessHandler`s. It returns separate `actions` and `handlers` lists in manifest order. A duplicate, missing or conflicting definition rejects the entire set. Attach, poll, suspend and resume each Handler with its own selector and service authority. If the Process is lost, all its callbacks stop working; observing loss on one binding does not suspend or ACK its siblings. After an explicit reinstall, inspect each original receipt independently before deciding whether to ACK it. For TypeScript, pair each parser with its typed callback using `defineEventHandler`, then pass the prepared Handlers and an explicit Action list (possibly empty) to `serveHandlerSet`. The `ready=demo.3` example (`--two-handlers`) accepts a count object for `report` and a string for `title`. The single-Handler helpers still work.

With `aw-host/process-handlers`, call `ProcessHandlerBinding::attach(&store, &registry, &key, &authority, start)`. First attachment establishes a baseline. Replacement requires a **suspended**, compatible cursor and a strictly newer Handler registration revision. The original service authority, placement, Store generation, baseline and outstanding receipt stay in force. An active cursor, a same-numbered registration from a restarted registry, or a changed schema is not a restart grant. Inspect a refused attachment; do not clear the receipt or silently rebaseline.

### Poll and acknowledge an attached Handler

Use the executor returned by the original Store, not a descriptor:

```rust
let (active, executor) =
    store.events_handler_attach_executor(&reader, &key, &authority, start)?;
let poll = executor.poll(&authority)?;
```

For a Process use `binding.poll(&authority)?` instead. On `Delivery(item)`,
inspect the Event and any earlier attempt. Only after independent acceptance
call `executor.ack(&authority, &item.receipt)?` or the same method on
`binding`. Repeating the last ACK returns `advanced: false`. Neither polling
nor ACK invokes a callback. A pending receipt can be returned again; that
does not make a second invocation safe.

- Keep the Store and registry alive. Attachment, poll and ACK check the
  exact registration at commit. An unrelated publication is harmless;
  removing and reinstalling the same definition does not revive a handle.
  A different activation, Store reopen or restore invalidates the executor.
- Supply the current service authority each time. Delivery and fresh ACK
  recheck the original Event's source and disclosure. A blocked pending
  Event stays pending. Inspect placement and retention before recovering
  a lagged cursor.
- Exact Group and Sandbox `changed` selectors use the corresponding metadata
  authority. Poll and ACK do not confer roster or source access. A visible
  move off the Store lags the cursor; authority loss blocks a pending receipt.
- Process attachment, poll and ACK check the selected connection at the
  commit of active work. Observed retirement rolls back active attachment,
  delivery/progress, or ACK. The Store can still record factual lag, such
  as an archived Project, without the Process and without treating a pending
  receipt as accepted. The check does not hold the Process lock through
  commit or guarantee future liveness. Withdrawal alone does not suspend
  the cursor.
- Descriptor-based `events_handler_poll` and `events_handler_ack` remain
  administrative operations under service authority. They can advance
  durable state. Never use them as a fallback for a stale executor.

To disable a live Handler deliberately, call `binding.suspend(&authority)?`. This consumes the binding and uses the same one-use Store target captured at attachment. A successful suspension stops durable delivery, preserves any pending receipt, and leaves sibling callbacks alone. It is not an ACK, cancellation of an in-flight callback, withdrawal of the definition, or proof that the Process exited. Dropping the binding alone does not suspend the cursor. On error, inspect the original cursor rather than suspending by name.

For a Handler that also reads a typed Event page, `aw-host/process-handler-events` enables both `process-handlers` and `aw-extensions/store-events`. The [two-Agent example](../../crates/aw-host/tests/process_handler/event_page.rs) passes a checkpoint from an inbox delivery, then separately releases one page from the meter Agent. A receipt is not a View grant on the meter. The page cursor cannot advance the inbox receipt; ACK that receipt separately.

After authorizing disclosure and effects, pass only the released fields to
`binding.handler().invoke(ctx, body)`. To get a Rust value, use
`invoke_typed::<T>(ctx, body, &approved_result_schema)`. As with Actions,
a different schema refuses dispatch; a schema-valid return that fails Rust
decoding retires the shared connection. Neither result advances a receipt.
After a decode failure, inspect possible effects before considering replay.

For automatic loss handling, drive `binding.suspend_on_retirement(&authority)` in the host’s task scope for each attachment. Dispatch concurrently through the same Handler obtained from `registry.snapshot()?.event_handler(&key)?`. Liveness and member availability checks retire the selected connection when they observe idle output or EOF, even with a live leader. Dispatch checks that leader again after preparing the request, before consuming an ID or writing. Neither check is a lease. While supervision is armed, the same reader wakes the host on idle output or closure, including after a sibling’s valid reply. That reply stands; the outstanding receipt still needs inspection. Unix child notifications (a timer on non-Unix) prompt an exact leader check; neither the notification nor a busy callback proves exit. Cancelling the wait retains the suspension target. An observation error requires host attention.

Alternatively drive `binding.suspend_if_retired(&authority)` on host liveness checks. Neither attachment nor registration spawns a watcher. Both paths target only the captured activation. There is no implicit restart or permission to rerun the outstanding receipt. The [real-child example](../../crates/aw-host/tests/process_handler.rs) checks the old result before ACKing after explicit reload.

TypeScript authors can use [`serveEventHandler`](../../examples/process-extension-ts/handlers.mts) with an input schema, a pure synchronous parser and a text-returning callback. The [ready example](../../examples/process-extension-ts/ready.mts) accepts just the released count, not the full Event or receipt ID. Its `Ready: 3` return is data; the host retains the receipt and ACK authority. For a mixed peer, `serveActionHandler` routes by role **and** local ID. The example’s `--with-action` mode advertises manifest `demo.2`: `report` as an Action takes text and requests a setting, while `report` as a Handler takes the released count and requests no ports.

To give the Action a different input type, pass a `defineAction(...)` result in the mixed offer’s `actions` list. In `ready --typed-action` (`demo.5`), select Action `report@v2` for `{title}` and Handler `report@v1` for `{count}`. The host checks the selected schema; the child runs only that member’s parser. The Action still needs a separate `prefix` release, even when the Handler has a pending receipt.

### Resume a durable Handler

`events_handler_activate` uses `start` only on first activation. A compatible
resume preserves the baseline and pending receipt. It cannot roll back the
registration or change the service authority, selector or schema. Inspect
outstanding effects before using `events_handler_rebaseline`: it explicitly
replaces the cursor and discards its pending receipt.

After restore, even a replay of the same Event at the same activation number
gets a new receipt. ACK only the current delivery. Use the Event ID, not
the receipt, for product idempotency.

### Suspend only the Handler activation you observed

For delayed host work, call `store.events_handler_prepare_suspend(&definition, &authority, active.activation_generation)?` while the selected Handler is active. Later, `target.suspend(&authority)?` checks the service authority and the original open Store, restore generation, registration and baseline in the suspension transaction. It stops delivery without consuming an outstanding receipt. Use `events_handler_suspend` for an explicit administrative disable by name. Neither API detects Process exit. A restart that reuses the same durable registration and baseline is indistinguishable at this layer; the host must establish fresh executable identity on replacement.

## Pin a native Event, handler or View

For checked harness preparation, pass a `ComponentVersion` in place of the
schema number. For example, in `ExtensionRegistry::register`:

```rust
let key = registration.event_type::<Decision>("accepted", ComponentVersion::new("decision-v2", 1)?)?;
```

The graph must name that Event's extension, ID, revision `decision-v2` and
contract version `1`. The Event payload still uses schema 1. The same rule
applies to `event_handler`, `view` and `wire_view`. Bare schema numbers still
work for ordinary registration and lookup, not for checked harness pins.
Neither the pin nor a matching schema grants access to an Event or View.

`SessionStore::events_publish_typed` and `SessionHandle::publish_typed_event` check the exact Event key before encoding and again at Store commit. A same-name reinstall cannot finish a publication prepared with the old key. Unrelated registry changes do not invalidate it. Host publication keeps the writer selected before encoding; Turn publication uses the writer recorded by the running Turn. A transfer away and back cannot finish the old publication. Registry contention can return a conflict without committing the Event; manual Events need no registry fence. Custom Event data must be an object of at most 4096 compact JSON bytes, including escapes, with nesting depth at most eight (root at zero). The Store and ABI 3 Event port use the same check. These bounds apply to the encoded value, not to memory or time spent in a trusted native serializer.

`SessionStore::events_read_typed_page(&reader, &key, &actor, &agent_ref, after, limit)` reads one registered schema from one canonical Agent. Start at `Now` or `Earliest`, then pass the returned `next` checkpoint. Each `TypedEvent<T>` carries the original Event ID and decoded data. A manual Event with the same subject does not occupy a result slot. The normal scan bound, current access, disclosure and retention checks still apply. A compatible reinstall can resume with a fresh key; a different schema or an untyped read cannot reuse that checkpoint. Reading neither advances a Handler nor ACKs a receipt.

To wait on a typed checkpoint in Rust, use `store.events_read_typed(&mut reader, &key, &actor, &agent_ref, after, limit, wait_ms).await?` with one registry reader per waiting task. `Now` and `Earliest` return a baseline immediately. A checkpoint wait (0–30,000 ms) rechecks the original key and current access on each Store wake and at timeout. Manual Events do not become typed results. All scans for the call share one 4,096-row allowance; an empty page can carry a new `next` checkpoint. Use that checkpoint to continue. This does not give a Process callback a waiting port or extend a previous release.

For a native Handler, call `reader.decode(&key, delivery.event.schema.as_ref(), delivery.event.data.as_ref())?` on an authorized delivery. Use `decode_owned` if you can move the JSON payload into the decoder. Both reject the typed value if deserialization withdraws the selected Event type; an unrelated registration does not invalidate the key. This check neither undoes effects inside trusted Rust code nor advances the pending receipt.

### Event mutations after a writer transfer

For an attached Actor, pass its **original** epoch via
`CallContext::with_agent_state_writer_epoch`. For a Store-level
[Process offer](#publish-one-host-prepared-event), pass
`aw_store::AgentStateOrigin::new(agent.as_str(), Some(epoch))`
instead of the unbound `&agent`. Never refresh an old Actor from
the current Workspace writer.

- A fresh marker needs the origin writer when bound and the current
  writer of the exact open source. Keyed typed publication pins the
  source writer across encoding or Process preparation. A running
  Turn publishes under its recorded writer, not today's replacement.
- Subscription changes require the recipient writer independently of
  the bound origin. Automatic selection runs outside Store locks.
  Implement `EventRuntime::select_subscription_wake` without side effects:
  return an `EventWakeSelection` with the exact admission and recipient
  Actor's writer epoch, or `None`. The Store rechecks the recipient and
  commits a grant only with a changed rule. An unchanged active rule
  keeps its generation, grant and backlog. For live wake recovery,
  pass the attached recipient's original writer epoch to
  `SessionStore::reconcile_event_wake`. A native scheduler that only needs
  acceptance can use `SessionStore::deliver_event_wake_window` with the same
  selected rule and epoch; it does not queue work or wake a worker.
  Source and finite Job constructors retain their own wake authority paths.
- For Host calls, retry the same key under current disclosure. For a
  Process offer, inspect the original operation instead of invoking
  again. Receipt replay skips selection and notification. An old enable
  cannot rearm a fulfilled or disabled rule. Use a fresh key and current
  authority to rearm. Directory watches still require the original watch
  writer and file grant. [Recover accepted Inputs](#recover-native-event-delivery)
  through the recipient, not by republishing the Event.

### Publish a typed Event from a bound Agent

For standalone Host metadata, approve the public object for the **current
Agent** before calling. Use the Host's authenticated operation key and
a live `EventKey<T>` pinned with a `ComponentVersion`:

```rust
let types = registry.event_types();
let receipt = service.events().publish_typed(
    &context, &operation, &types, &accepted, &decision,
)?;
let id = receipt.value; // Some(original Store Event ID)
```

- The synchronous call spends one admission. A fresh publication
  requires Control of the idle, open origin. The Store checks the
  source before native serialization and again before commit, including
  access generation, Agent revision, history head and Store generation.
  It derives the subject and disclosure manifest. No source override.
- The serializer runs without Store or registry locks. Use a deterministic
  encoder without side effects. The 4,096-byte object and depth limits
  apply to its output. Cancellation and deadline checks cannot preempt
  trusted Rust code. A stop after commit does not undo the Event.
- With `events_with_runtime(Some(runtime))`, only a new commit calls
  `runtime.published()`. A matching retry returns the same ID even if
  the Agent is now busy or closing. A different schema, implementation
  revision, encoded object or ordinary marker conflicts. Retrying with
  a live key runs serialization again; it does not publish again.
- After a lost reply or key withdrawal, use
  `service.operations().published_event_id(&context, &operation)?`.
  The original caller and origin scope, current Control and manifest
  disclosure still apply to this Host receipt. Lookup needs no registry.
  The ID alone does not verify a payload or callback. A missing ID or
  refusal is not permission to retry under another operation key.

Keep Turn and Handler dependencies on their original paths. Do not
publish protected or derived data through this standalone call.
[Process Actions](#publish-one-host-prepared-event) still require their
own one-use release. Control continues to expose a marker, not a payload.

### Read typed Events from a bound Agent

Given a live `EventKey<T>`, a registry reader, the trusted Host
context and the source `aw_control::AgentRef`:

```rust
use aw_host::service::events::{EventReadAfter as After, EventReadOutcome as Read};

let events = service.events();
let start = events.read_typed_page(&context, &reader, &key, &source, After::Now, 32)?;
if let Read::Page(baseline) = start {
    let outcome = events.read_typed(
        &context, &mut reader, &key, &source,
        After::Checkpoint(baseline.next), 32, 5_000,
    ).await?;
    // Inspect `outcome` before adopting a new checkpoint.
}
```

- Use `read_typed_page` for an immediate read, or `read_typed` with
  0–30,000 ms and one mutable reader per wait. Both take limits of
  1–256. `Now` and `Earliest` return an empty baseline. A wait shares
  one admission and a 4,096-row scan budget across wakes.
- Resume with `page.next`, even after an empty scan. Keep the same
  caller, origin Agent, source Agent and schema. Another origin,
  an ordinary Event reader or an unbound Store reader cannot resume
  this checkpoint. A compatible reinstall needs a fresh key.
- The Store rechecks origin View on every read, including at timeout.
  A revoked origin fails the call. Losing source View denies a fresh
  baseline; existing checkpoints privately skip hidden rows.
  `AuthorizationUnavailable` returns no progress. Keep the previous
  checkpoint for retry. On `CheckpointStale` or `CheckpointExpired`,
  reread authoritative state and establish a new baseline.
- Only schema-matched, disclosed rows reach native decoding, outside
  Store and registry locks. After decoding starts, the Store rechecks
  the origin, source and applicable disclosure manifests before another
  row can enter the decoder and before returning the page. A failed
  authority recheck withholds the page and checkpoint. Cancellation and
  deadlines are checked between rows, not inside trusted code. A schema
  is not proof of who published the Event. This API neither acknowledges
  Handler deliveries nor releases data to a Process or model.

## Restore history with its current viewers

On a trusted `EmptyCheckpointRestore` bound to the destination writer, use
`.for_history_viewers(checkpoint)` with `AgentHistoryForkAccess::Inherit`,
the explicit destination Project and no task. This selects the existing
history constructor, not a source sharing policy. The Store checks same
owner and Domain, Derive, cross-Project Share, the disclosure dependencies
and the complete View-only direct ACL before the host pins the empty root
and again at publication. Alternatively use `.for_history_custom_viewers(checkpoint, principals)`
with a `Custom` request containing the same ordered principal refs, each with
`AgentPermissions::VIEW_ONLY`. This approves an exact ACL without inheriting
source grants. The Store reuses the same history checks for each viewer; a
private source ceiling still prevents sharing. Neither mode grants source
access. See [CLI selection](CLI.md#import-checkpoint-history-into-an-empty-sandbox).

## Restore a versioned Git baseline

For an Actor-bound host, pass `aw_store::SourceCaller::bound(&actor, project, epoch)`
through Sandbox construction, close, source changes and cleanup, and through
checkpoint creation and restore. Use the original authenticated Project and
writer epoch, never values from the request. For `EmptyCheckpointRestore`
use `.with_writer_epoch(epoch)`. Passing a bare principal is for trusted
unbound hosts. The binding limits new work; it is not a grant or a replay key.

Before reading private restore policy, call `SessionStore::checkpoint_replay_restore`.
Only on `Ok(None)`, call `checkpoint_preflight_restore` to check the live
source, history audience and destination writer. For Sandbox creation and
derivation, `sandbox_replay_create` includes the fresh writer and parent
checks on a miss. Neither check grants physical access or reserves a layout.

Use `GitCheckpointRestoreHost::restore_versioned_baseline` for independently
retained destination versions, not to replace captured checkpoint sources.
After interruption, check `checkpoint_replay_recovered_restore` before
opening approval for `resume_exact`, or `checkpoint_replay_abandoned_source_restore`
before `abandon_exact`. Use the original `CheckpointRestoreRequest`, request
ID and `CheckpointRestoreLayout`. For standalone Sandbox construction use
`sandbox_replay_recovered_create` or `sandbox_replay_abandoned_create`.
`baseline: Some(set)` must match every original anchor, including access and
checkpoint policy; `None` selects only captured sources. Prepared restore,
standalone baseline creation and derivation reserve both destination paths
with the source set before materialization. New Unix reservations, including
first-source attachment to an empty Sandbox, block alternate lexical spellings.
The exact layout for publication does not change. Interruption retains the
original keys until publication or proven abandonment. Older receipts keep
whatever they originally claimed, including raw-path keys or source-only scopes.
A destination path previously used by a Session requires factual layout
release from its original source Sandbox. Logical close of an ambient
Session is not that proof. An unused open Sandbox also blocks an isolated
construction if either path is lexically equivalent. The host still verifies
physical isolation.
For metadata-only `sandbox_create_fresh_with_sources`, a nonempty set requires
an isolated layout whose paths have not been used by a Session. An empty set
cannot publish an alias of an open source-bearing or held source-only layout.
The operation neither materializes sources nor authorizes reuse of an old layout.
Before capture, parent derivation, source effect preparation or changing
an existing SourceSet, the Store checks both paths for other open Sandboxes
and unreleased Session use. This includes metadata-only final detach, before
its physical verifier runs. Opening a direct execution handle checks prior
use once, not on every journal read. Only the original Sandbox's exact
binding is exempt. Physical cleanup also checks layout release, exact
materialization identity and closed managed dependencies. Logical close
is separate from disposal.

Git resume checks the original writer epoch, destination, full source limit
and current authority when reclaiming the operation, before asking for a
physical fence. This applies even when the receipt supplies the source
selection. Publication checks again inside the commit. Inspection never
rematerializes. The host holds a fresh whole-layout fence through settlement.
Cleanup of an unpublished candidate requires the current writer, not the
former epoch. Abandonment releases only private worktrees, not baseline refs.
Git checks the candidate before reconciling its private index. An index lock
or another operation’s private index artifacts block worktree removal.
See [CLI approval and recovery](CLI.md#restore-history-with-a-retained-git-baseline).

## Verify live Git retention

Before opening private policy, call `checkpoint_preflight_restore` with
the taskless restore request. Pass the same caller, request, fresh layout
and whole-set approval callback to `GitCheckpointRestoreHost::verify_retention`.
The Store checks the live history, writer, exact captured set, layout
and source leases before approval, after the host acquires the physical
fence, and again under that fence before returning. Git runs outside SQLite.
The aggregate `GitRetentionStatus` is an observation, not a stored compatibility
flag or an instruction to recreate missing refs.
See [CLI status and exit codes](CLI.md#verify-a-live-git-checkpoint).

## Reconcile retired Git references

A bound host passes its original writer epoch to
`checkpoint_delete_host_with_epoch`. Retirement never releases a Git ref.
Before opening private policy, call
`store.checkpoint_retention(actor, id, Some((project, epoch)))`. Pass that
observation to `aw_host::source_checkpoint::reconcile_preflighted_git`
with the independent approval fence. The Store rechecks the retained set
and writer at claim. An uncertain release preserves the original anchors
for explicit reconciliation. Settled cleanup skips the driver.

## Preflight a Sandbox source change

For an offline attach or replacement, call `sandbox_preflight_attachment`
with the original caller, Sandbox, request ID, replacement flag and
`SandboxAttachmentIntent`. Use `Recover` for resume and explicit replacement
continuation. For an unresolved request this checks the original writer,
quiescent layout and size of the resulting set, including unchanged siblings.
Claimed or accepted Actor Queue delivery blocks quiescence even without a Run;
pending work alone does not. Use `Abandon` for cleanup. Success only permits
proceeding to the independent policy check. Match the approved revision and
anchor with the exact replay or recovery API; do not substitute the current
revision.

For a keyed setter, `sandbox_replay_source_binding` and
`sandbox_replay_source_release` check the requested layout on a miss.
No incoming source is probed for leases on a caller's word alone.
Preparation still checks the approved selection and claims all scopes.
See [managed Git sources](CLI.md#change-a-managed-git-source).

## Release an unarmed finite Process layout

After exclusive reopen, `SessionStore::release_unarmed_finite_process_layout`
checks the original Actor, writer epoch, finite Job generation/ref and one-based
node coordinate. Both paths are recovered from the immutable Session binding.
No caller-supplied Process status, root or inspection result is accepted.

If the router generation was lost, call
`store.finite_job_recovery_generation(&actor, &binding, &canonical_job_ref)?`
with the Job root, not a node. The exclusive owner checks the original
Actor and writer and returns a selector only for a single reservation.
Even a withdrawn second reservation makes the ref ambiguous. In that case
use the independently retained original generation, never the new router’s.
Lookup neither releases a claim nor proves that a Process started.

The routed runner checks the Process backend before arming. An unsupported
containment requirement discards the command and leaves the reservation
unarmed until the runner settles `NotStarted` or a cold owner recovers it.
For a supported command the original Tool grant and router registration
must still be live on the spawn lane. The native router uses
`FiniteProcessLayoutUse::arm_with` to recheck the Job, writer epoch, Actor
access generation and Agent admission, commit the arm, then retain the
owner’s Store connection through synchronous spawn. Never await or reenter
the Store in that callback. A bare `arm()` does not retain this fence.
Live settlement checks the complete path set and each path's original
node and arm state. A mismatch releases nothing.

Only a complete unarmed claim from a prior Store owner can be released this
way. Repeating the call confirms the same released reservation without
writing another release. Armed, legacy, missing and mixed claims are refused.
This never settles the Job, replays a command or grants execution.

For a complete armed or legacy hazard, an offline operator who has
independently excluded all surviving workers can use the
[manual override](CLI.md#release-one-abandoned-process-layout).
The trusted Host equivalent is `release_finite_process_layout` with the
same selectors and `FiniteLayoutRecovery::OperatorConfirmedQuiescent`.
It also requires current Manage on the original Agent and a live Project.
The Store records a manual hazard resolution, not no-start or a proven
Process exit. Never choose this mode automatically after a refusal.

## Run a fixed Process on named Git sources

`GitNativeSourceHost::build_execution_with_process` accepts the registered
foreground Process alone or with native peers. To add `batch`, use
`build_execution_with_process_graph`. Both use the original Job runtime and
recheck the approved Git layout, including read-only siblings. The parent
is a path coordinate, not a granted working directory. The trusted driver
must enforce every effective access mode and its physical containment policy.

Use `PreparedSandboxEffect::into_owned()` to queue inert work. Native and
finite Process workers claim named sources on entry. Discarding an unstarted
task leaves no claim; losing the awaiter after admission cannot release one.
Run reconciliation needs the original claim-gated route to prove no-start.

### Release a recorded Process effect

After exclusive reopen, the trusted Host can finish a missed release
with [source-process-release](CLI.md#release-a-recorded-source-process)
or the same Store method. Neither takes a Process implementation or
an inspection callback:

```rust,ignore
store.sandbox_recover_recorded_process(
    &manager, &agent_ref, turn, &call_id, node, &sandbox_ref, &driver_key,
)?;
```

Use the original call with `None` for a direct Process, or the constructor
call with `Some(one_based_node)` for a Graph. Retain the original
Sandbox driver's `DriverKey`, not a registration revision. The key selects
a fact, not execution authority. The Store checks current Agent and Project
authority, the original writer epoch, closed owner Run and complete named
bindings even on replay. A fresh release also needs compatible SourceDrivers.

A missing proof is a refusal before lease reclaim. Neither a child exit
nor an interrupted Turn supplies it. A runtime spawn I/O error can occur
after child creation and is not no-start proof. A release settles only
that effect: the Run hazard, Input, Queue and provider outcome are separate.

For independent physical recovery, use `recover_source_process` or
`recover_source_process_graph_node` with the original call and driver.
Inside the inspector, pass the independently authorized `GitSourceFence`
to `GitNativeSourceResolver::pin_process_recovery`. Return the pins **with**
the driver's independent proof of permanent quiescence. A checkout match
or terminal record alone is insufficient. Recorded releases replay without
opening Git. Then use `SessionStore::reconcile_source_turn` or the [offline
command](CLI.md#reconcile-a-process-capable-source-turn), not native-only
reconciliation. The reconciliation command opens the exclusive Store as
the local principal. It needs no live Process driver or launch grant and
cannot replace a missing release. Recovery issues no execution grant.

## Native driver registration

`aw_agent_core::ExtensionRegistry::register` can publish Source, Sandbox and Vault
implementations together with Hooks, Events or Views. The builder takes local driver
IDs and supplies the extension namespace. Use `root.source_drivers()` with
`SessionStore::open_with_sources`; the Sandbox and Vault facades likewise feed their
existing consumers. A snapshot and a leaf reader resolve the same typed handle.
Registration does not bind a source, authorize a process or grant a credential.

For a new signing provider and a preselected stdio broker, use
`provider.register_with_broker(&root.vault_providers(), store.clone(),
&actor, agent_ref, entry, writer_epoch)?`. Selection failure publishes
nothing. With an already registered provider, use `SigningBroker::select`.
Neither creates an Agent grant. Selection checks the owner and writer
through key validation. A fresh attachment, even an unchanged one,
checks the current grant conditions before reading the key. Replaying
a settled request reads its receipt, not the key.

A bound local owner can use `SessionStore::agent_vault_maintain_host`
with the original writer epoch, exact Agent and request ID even when
the provider is offline. Only `binding: None` can commit a new change.
Use `agent_vault_list` with an independent metadata guard for redacted
summaries. Neither operation requires a provider handle.

Process broker launch checks the key inside the original launch fence.
Each reply requires the original provider decision, grant revision and
current writer. Reattaching the same entry cannot revive an old Process
broker. Replaying a withdrawal cannot remove a later grant. Reopening the
configured provider creates a new authority; old grants do not revive.

For a checked harness dependency, supply the native implementation revision and
interface version at registration. For example, inside `root.register("example", …)`:

```rust
let version = DriverVersion::new("git:v2", 1)?;
let key = registration.source_driver(("checkout", version), schemas, implementation)?;
```

Declare `SourceDriver / example / checkout / git:v2 / 1` in the graph, then call
`resolver.source_driver(&reference, &key)?` inside `FrozenComponents::from_resolved`.
`sandbox_driver` and `vault_provider` work the same way. Builtin keys use owner
`aw:builtin`; an extension named `builtin` remains distinct. Bare keys still work
for direct use, but cannot satisfy checked preparation. Source artifact schemas,
Vault projections and local registry revisions are not component versions.

Root CAS covers the whole publication; leaf CAS uses that leaf's revision. An
aborted handle cannot resolve a later retry. Drop retained snapshots and other
facades before exclusive driver maintenance. The Store still checks live users,
retained artifacts and recovery compatibility. See the [native Host consumer](../../crates/aw-host/src/source_process.rs).

### SourceDriver compatibility

Implement `SourceDriverCompatibility::validate_retained` for every native
SourceDriver. Check the original binding, checkpoint and anchor, binding and
materialization recipe, or recovery descriptor and its original input. Reject
missing evidence you need. `resolve` checks schema support only. Validators
can run inside a Store transaction: no I/O, effects or Store/registry reentry.
`SourceDriverRegistryReader::with_validation` checks a batch against one
immutable definition version, without holding a registry lock. Store startup
uses it for retained bindings, anchors and unresolved receipts, then rechecks
the live revision before committing compatibility diagnostics.

Install drivers before opening the Store. Missing or incompatible definitions
leave affected dependencies in `RecoveryRequired`, not permission to replace
the input, retry an effect or discard custody. Startup diagnostics commit
only against the SourceDriver revision validated, with no registry writer
held while the driver runs. The Store validates again at use.
To upgrade with retained dependencies, explicitly implement
`SourceDriverUpgrade<Previous>` (even for `Self`) and validate the predecessor
configuration. `replace_compatible_source_driver` checks that contract and all
retained artifacts before publishing. Failure preserves the original handle
and revision. Success does not clear startup diagnostics or grant access.
Removal and dependency-free replacement refuse at the first retained artifact,
without running the driver's compatibility checker. Incompatible artifacts
still pin their driver.

An unresolved mutation still pins its driver. Maintenance of an unrelated
driver requires proof for **every** outstanding mutation: a single owner
in the current Store generation, a complete hazard set and original evidence:

- Capture, restore, Sandbox construction or attachment: an unresolved
  receipt. Attachments also pin every prior binding’s driver, including
  a replaced source. The unpublished Project, revision, layout and bindings
  must still match. First attachment fences the root and working directory.
- Direct Tool or Graph node: the stopped or fenced owner's attached,
  closed Run, exact Input, journal claim and terminal evidence, unchanged
  Agent–Sandbox binding and complete source set. A closed Run is **not**
  physical settlement. Recover the original effect separately.
- Cleanup: match the retained anchors of a retired checkpoint or the
  full retained layout of a closed Sandbox. Named release requires the
  original Applied materialization and exact open Sandbox revision.
  Sibling bindings stay pinned. Maintenance neither retries physical
  cleanup nor releases the mutation barrier.

Active, raw, partial or otherwise unattributed leases block all driver
changes. An empty dependency list is not clearance.

## Reviewed Git worktree handoff

With `aw-git/source-driver`, a trusted host can preserve staged changes
separately from working changes in a new detached checkout:

```rust
use aw_git::{RepoPath, Repository, source_driver::WorktreeHandoff};

let repo = Repository::discover(trusted_git, source_checkout)?;
let selected = [RepoPath::new(b"new_file.rs".to_vec())?];
let plan = WorktreeHandoff::plan(&repo, fresh_private_destination, &selected)?;
let reviews = plan.reviews()?;
// Display the existing Review values, base, and selected paths. Obtain
// confirmation for plan.identity() and retain its descriptor in the
// host's original Prepared receipt before executing under live fences.
let child = plan.execute()?;
assert_eq!(plan.inspect()?.root(), child.root());
```

The read-only plan pins the base, separate stage-0 and Git-normalized
working-tree fingerprints, selected untracked paths and approved physical
locations. It does not retain three complete tree maps while waiting for
review. The Review set is checked against the actual tree delta, not just
Git's status listing; staged, unstaged and selected untracked diffs use
the ordinary Review primitive and one status scan. The aggregate patch
limit is 2 MiB. The selection is bounded by the existing path-count limit
and 512 KiB of literal path bytes. Changes to the reviewed content or
base refuse the old plan.

Only explicitly selected eligible untracked regular files are transferred.
Ignored and unselected files are excluded. A staged deletion that reappears
as an untracked path is excluded unless selected. Hidden/conflicted/
intent-to-add index entries, missing staged blobs, executable filters and
submodules are refused. Normal Git normalization applies to tracked content.

Execution reuses the checked private-index and locked-worktree
materialization, writes the approved blobs to the shared object database,
creates the specified child and verifies both child trees. It never
rewrites the original index or working files. No implicit Agent binding,
checkout selection, branch creation or grant follows.

For cold inspection, retain the serializable
`WorktreeHandoffDescriptor` from `plan.descriptor()`. It contains the
original identity, base, fingerprints and exact selected paths, not the
source content or absolute source/destination locators. Supply the
original, independently approved physical locations again:

```rust
use aw_git::source_driver::WorktreeHandoffDescriptor;

let retained: WorktreeHandoffDescriptor = serde_json::from_slice(prepared_descriptor)?;
retained.validate()?;
let origin = Repository::discover(trusted_git, approved_source_checkout)?;
let child = retained.inspect(&origin, approved_destination)?;
```

Inspection verifies the same repository, operation marker, detached base,
staged and working content and complete physical child namespace. It does
not recapture the parent's working files, execute a recipe, or delete
anything. Missing, partial, modified or mismatched results require
inspection; never automatically retry creation. Retain current source,
destination and Git administration authority through review, execution,
inspection and publication. A descriptor or Git lock marker is not a
grant. This direct library path leaves durable Prepared custody to the
caller. For managed Sandbox construction, use the owner below.

### Owner-managed reviewed derivation

With `aw-host/git-source-effects`, use the existing
`GitCheckpointRestoreHost::derive_reviewed_sandbox_exact` with the exact
open parent Sandbox revision, fresh layout, stable original request key
and all live human-approved `WorktreeHandoff` plans in canonical named
source order. The independent `GitRestoreFence` covers the original
parent sources, destination and Git backing through publication. Only
the exclusive Store owner can admit this effect.

The normal Sandbox constructor retains the review commitment in the
Git driver's recovery schema 5 before writing any child. The receipt
contains the pinned base, review digest, original binding and target;
it does not duplicate file contents or the selected-path list. Only
the live first-attempt plans permit execution. The original key's
published result is a read-only receipt replay, not a new selection.

After an uncertain result, reopen the same Store and use the existing
`resume_sandbox_derive_exact` with the original parent/revision,
request key, layout and renewed independent approval. Inspection
reconstructs the exact reviewed commitment from the child, verifies
its complete physical namespace, operation marker and binding, and
publishes through the original source barrier and held fence. Do not
recapture or replay the parent. Ordinary derivation, older recovery
schemas, checkpoint semantics and automatic clean-parent delegation
are unchanged. No new SQLite schema or operation ledger.

Replace or retire an exact unchanged reviewed child via the existing
managed source replacement/release/close lifecycle. A missing child is proven absent
only when its original registration is also absent. Partial or
changed materializations remain unresolved; no implicit discard.
### Offline reviewed handoff

Use the existing private `sandbox-derive` approval document, adding
`reviewed_sources` with one named selection for every required parent
source. Paths are literal UTF-8 repository-relative names, not globs:

```json
"reviewed_sources": [
  {"name":"code","selected_untracked":["new_file.rs"]}
]
```

An empty selection includes only tracked staged and working content.
The other approval fields (Store, manager, exact parent revision, binding,
repository identities and private destination) keep their existing meaning.
Keep independent source and Git-backing authority; this offline profile
still requires private ordinary parent checkouts and a fresh named layout.

```sh
aw sandbox-derive --state-dir "$STATE" "$APPROVAL" "$PARENT" "$REQUEST" --review
# Inspect every source and change in the returned JSON.
aw sandbox-derive --state-dir "$STATE" "$APPROVAL" "$PARENT" "$REQUEST" --review-digest "$DIGEST"
```

Preview uses the original read-only construction admission and Git Review.
It discloses the independently approved source/target, base, selected paths,
tree fingerprints and complete diff lines, under a 2 MiB aggregate patch
budget; truncated reviews are refused. It creates no construction receipt,
Git object, index change or worktree. Retain the returned `review_digest`
and original request key. The digest binds the Store, manager, parent
revision, destination/layout, request identity and exact source plans.
Confirmation reconstructs the same plans and refuses a mismatch before
Prepared admission. Reviewed approvals cannot take the ordinary derive
path without confirmation; initial reviewed construction is offline CLI
only, not an implicit stdio/model operation.

Use the existing `--agent-recover` (or explicitly authorized
`--agent-abandon`) on the original request; never generate a fresh key to
resolve an uncertain outcome. Applied receipts replay without opening
the approval again. Unresolved recovery uses the original owner recipe,
not the current review or untracked selection. The local
[VS Code consumer](../../examples/vscode/README.md#review-a-worktree-handoff)
renders the complete preview and confirms its original digest through this
same CLI. It refuses dirty text buffers, retains the original request key
and never saves or switches the editor workspace. The offline profile
does not attach or activate a running Agent.

## CLI subprocess integration

SDK clients spawning aw now supply canonical long options only, including --provider-profile, --model-id, --provider-base-url, --state-memory-only, --tools-mode and RPC subcommand --agent-stdio. The standalone Rust and Python RPC examples were updated to use those exact aw arguments; their own example-client parameter naming is independent. All previous CLI long aliases have been dropped. The offline aw cli schema v2 is the supported machine-readable flag inventory, with NO old-name migration fields. No compatibility switch or argv rewrite helper is shipped.

The schema preserves typed Arg IDs, short flags, environment names (never values), defaults, accepted values, requiredness and headings for the compiled feature cut. CLI naming does not create tool, account or Session authority. Pin a repository revision for these pre-1.0 source libraries; current validation is listed in [release readiness](../plans/release-readiness/TODO.md).

---

## E5 — public versioned C ABI and independent native C11 consumer

New portable package aw-embedded-ffi (no_std+alloc; wasm32v1-none check) exports the 11 C ABI v1 functions declared by include/aw_embedded_ffi.h: ABI/layout inspection; create/start/model_step/tool_step/cancel; state and bounded answer/trace copies; explicit destroy. No C strings or mutable Rust references cross the boundary, and all host input labels/tool/source grants and the callback table are copied on construction. Future structs must honor exact tool-array stride and prefix-compatible config/callback sizes. No implicit allocator/panic, std provider, network, credential fallback or background effects in this portable rlib.

The independent C11 test under examples/sdk-embedded-ffi-staticlib proves ABI layout, read/write buffer bounds, two genuine model callback steps, one source-authorized tool effect, journal order and final ten events. It tests negative ABI shapes, callback reentry BUSY without violating Rust mutable aliasing, dynamic grant revocation, refused tool intents and uncertain tool receipts, and also conservatively blocks disposal of an ambiguous paid model callback after ModelStarted but before ModelSettled. The native C staticlib wrapper intentionally uses a standard C runtime and panic=abort; **not** an E4 libc-free final C executable or E6 firmware. Future true embedded C host owns allocator/panic and hardware/transport callbacks. See [E5 ABI README](../../crates/aw-embedded-ffi/README.md), [independent C link fixture](../../examples/sdk-embedded-ffi-staticlib/README.md).

---

## E4 — independently embeddable safe Rust Agent, native ELF libc-free host

E4 adds ONLY an independent example consumer, not a new SDK Engine. A real no_std+alloc aw-embedded Agent backed by the SAME aw-agent-kernel transitions as hosted aw-agent-core is built with a target-local panic=abort closure; the separate native Linux host supplies its own bounded allocator, panic handling, memcpy/memmove/memset/memcmp/bcmp compiler primitives and raw write/exit syscalls. Its ELF is linked without startup CRT, libc, dynamic loader or imports, audited and actually executes the independent E3 fake model/tool/journal path. Debug and release native executions and a fail-closed negative/panic witness pass. The safe aw-embedded/aw-agent-kernel public API and the full standard std-first hosted Agent are unchanged.

The example is under [sdk-embedded-native](../../examples/sdk-embedded-native/README.md) and its reproducible test is the removed aw_e4_native_libc_free_smoke helper. This is **Linux x86_64 native libc-free**, NOT x86_64-unknown-none firmware, an ARM board runtime, or an E5 C ABI SDK. A Rust extern C _start/host compiler symbol is not a public opaque aw ABI. The C ABI is documented separately above; firmware and additional native targets remain in [embedded platforms](../plans/embedded-platforms/TODO.md).

---

## R12 external RPC clients and bounded public Agent events

The std-only aw::headless::Driver calls the ordinary hosted Agent, never constructs a second provider/tool loop. Output and stdio RPC serialize bounded public event projections only, retaining actual provider-account custody and tool-origin restrictions in the host. A request ID is unique within the process but does not certify global durable idempotency. Separate accepted, delta/receipt and settled events make network or pipe ambiguity explicit; the exact saved Session must be inspected rather than automatically resending an uncertain prompt after reconnect.

The standalone Rust SDK package aw-rpc-client-example in examples/sdk-rpc-client depends only on serde/serde_json and standard IO, not aw-agent-core, provider or Session internals. Its typed client reports TransportUncertain on pipe loss and rejects bad version or nonmonotonic messages. A Python standard-library-only client independently implements the same protocol. Both are tested as external processes talking to real full and minimal aw binaries and isolated mock SSE providers.

Bounded recent-message and tool-result projections omit raw signed provider-private continuation, OAuth/SecretStore credentials and headers. --diagnostics-protocol only logs event names and frame lengths to stderr; no raw wire capture.

---

## R11 — host-owned project resource admission and existing Agent boundary

One aw::project_resources::Catalog exposes bounded source-pinned scan/verify/trust/revoke, ancestor instructions, named prompt templates, SKILL.md and strictly typed named themes; no new provider/tool loop, remote service, script engine or secret store is instantiated. Source discovery is confined to explicit canonical UTF-8 project root and current descendant working directory via platform scoped_fs Root, with incomplete directory/symlink/hardlink rejection and max 96 files, 512KiB aggregate, 64KiB per source and 24 ancestor levels. Secret-free ProjectResourceTrust metadata is merged by existing locked FileConfig CAS; no authority can be derived from a project file. A host must validate trust at admission and revalidate before each new prompt.

A Rust host can register a `PromptRegistry` of `Content::Project { name, sha256 }` references as a typed Resource with `stage.resource(...)`. To render it, call `aw::extension_prompts::compose_project_resource(&definitions, &handle, &base, config_path, (root, cwd))`. The handle must resolve in that registry. The bundle must be nonempty and contain only Project references attributed to its registering Extension. Each render checks the current Project approval and each named template’s pinned digest. Approving edited files does not update a registered digest. The returned text contains quoted reference data; rendering alone does not modify an Agent, admit model context or grant a Tool.

The full and JSONL-minimal CLI share ResourcesArgs (--resources-*), and all model-visible user prompts still run through the established Agent with current account/effect journaling. Templates interpolate only user-supplied input and up to 16 explicit NAME=VALUE variables. SKILL.md accepts bounded name/description frontmatter only. Native UI UiConfig.theme_accent optionally overlays one validated #RRGGBB accent on the established System/Light/Dark semantic palette; no second theme renderer. Full SQLite SecretStore/OAuth and minimal explicitly selected env API secrets retain existing custody; no homemade JSONL secret vault or subscription OAuth is claimed. Named resources are intentionally disabled for browser/owner/Workspace hosts pending a separate authenticated trust interface.


---

## R10 durable compaction and conservative provider-attempt SDK (2026-10-10)

For a read-only native preview, publish `stage.compactor(id, version, implementation)` and call `snapshot.preview_compaction(&handle, &policy, &released_history)`. The callback receives borrowed public attempt IDs, prompts, answers and outcomes from the old prefix, plus any earlier summary. The retained tail, private continuation, Store and Provider are not passed. A successful result carries bounded text, the cut and its source digest; it is not a paid result or permission to insert text into context. [Runnable example](../../examples/sdk-host/examples/prefix_outline.rs).

CompactionPolicy (default Ask, Auto requires explicit paid authorization and a verified known destination window) produces a pure CompactionPlan whose complete public evidence is bounded and SHA256-bound to the current Session head, never provider-private thinking or a restored tool grant. Actual tool-free generation reuses the existing SummaryExecutor and a trusted SummaryJournal. SessionCursor optional backend-neutral compaction_journal/apply_compaction/compaction_ready returns fail-closed for unsupported backends. JSONL append-only begin/settlement/CAS preserves all raw TurnFinished data; successful existing summary can apply after restart without another provider call, unknown paid outcomes block inspection. Full SQLite retains existing ContextFlow. Both native full and JSONL-minimal CLI call the same aw::jsonl_compaction helper for JSONL mode.

AgentOptions.retry uses the distinctly exported PreDispatchRetryPolicy (0..=2 extra attempts; default 0), separate from the full SQLite store's own RetryPolicy. Every provider attempt has its own durable InvocationStarted/Finished ordinal. Error::BeforeDispatch from a TRUSTED Rust adapter positively attests no dispatch bytes, permitting an explicit bounded retry with exact same actor/model/account; generic Transport/Timeout/HTTP or streamed fragments NEVER satisfy that predicate. The standard adapter can attest a connection refusal outside an unconfirmed private round. No auto-replay of tool effects or hidden model/account rerouting.

`Agent::set_pre_dispatch_policy` accepts a count and first delay
(`initial_delay_ms`). The second delay doubles up to 60 seconds. The SDK
constructor keeps immediate retries; the [CLI policy](../../crates/aw-providers/README.md#retry-before-dispatch)
defaults to a two-second delay if retries are enabled. Cancellation and the
original deadline cover these waits. An adapter can classify a service 429
with `Error::provider_limit` without including provider error text. This
never authorizes a pre-dispatch retry.

For SQLite recovery, bind the trusted host's current `RetryCeilings` with
`SessionHandle::with_retry_ceilings`. Use that handle for preview, claim,
authorization, binding and execution. The Store-level methods don't know
host-specific limits. Claim, binding and journal restrictions intersect
with the operation's original policy at admission. `autonomous: Some(false)`
vetoes autonomous claims without converting them to interactive offers.
`RetryCeilings.restart` restricts startup only, not `pending_retries` or
explicit `claim_pending_retry`.

`handle.interactive_retry_for_turn(turn)` checks the exact Session and
Turn ID, not the prompt text or a page of open hints. `Ok(None)` means no matching hint; an error must not trigger a
fresh submission. Only the original actor can preview an interactive
retry or call `authorize_retry`. Session append permission is not enough.

Trusted hosts must recheck live effects and grants, obtain explicit
confirmation, call `authorize_retry`, then hold the scoped journal
binding through admission. Recovery can create `waiting_user` before
confirmation. Admission requires both the schedule and the original actor's
`llm.retry_authorized` event for this next attempt. For autonomous work,
`claim_due_autonomous_retry(&actor, client, at_micros)` returns a Store-bound
`RetryClaim`. It checks due waits in order, skipping a blocked Session
without consuming its wait. If all are blocked, it reports the first
block. To target only one wait on the current Agent, use
`handle.claim_pending_retry(turn, client, at_micros)`. This never falls
back to another Session or Turn. Inspect
`claim.operation()`, revalidate context and live grants, then hold
`handle.bind_claimed_retry(&claim)?` through admission. Use
`abandon_retry_claim(&actor, &claim)` on a proven pre-admission refusal.
An operation ID or matching client name alone cannot authorize admission.
`RetryPolicy.max_elapsed_ms` bounds new attempts from original admission,
including time offline. `PendingRetry.deadline_at` is exclusive (Unix
microseconds); `is_expired()` checks the current time. `policy_blocked`
also identifies a veto, exhausted attempt limit or due time outside
the permitted window. Blocked waits can still be inspected and stopped. The window never cancels a running call.
The [Agent terminal](CLI.md#scheduled-opening-step-retries) uses this exact
claim for `/pending retry TURN`, not `authorize_retry`.

### Bind a startup retry

For [opt-in startup](LLM-RETRY-RECOVERY.md#native-startup-recovery), wrap
original execution in `handle.record_opening_retry(None, drive).await`.
This requests evidence, not consent. On the exclusive owner, inspect
`handle.pending_head_retry()?`, not the first wait in `pending_retries`.
Recheck the latest Turn and live authority. Pass the result of
`agent.opening_retry_projection(&selected, prompt)?` to
`handle.claim_startup_retry(turn, projection)?`. For one deferred check,
`handle.startup_retry_at(turn, projection)?` returns a Unix timestamp in
microseconds accounting for known budget renewal. A resident owner can
instead `handle.wait_startup_retry(turn, projection).await?` to recheck
after timer, permit expiry, local settlement, changed limits or Stop.
Neither API claims work. Dropping the future cancels observation only;
without a bounded wake a hold returns immediately. A caller-provided job
clock can select a claim, but admission checks the stored due time against
the Store clock.
Revalidate the same Turn and selection when due. On the fork, compare the
fresh projection with `claim.startup_projection()`. Use the fork journal's
`guard = fork.bind_claimed_retry(&claim)?` for
`fork.record_opening_retry(Some(&guard), drive).await`. Never substitute
a general claim on refusal.
`Provider::retry_projection` defaults to `None`; implementations must not
resolve secrets, perform I/O or invoke inference to compute it.
For [settled Tool checkpoints](LLM-RETRY-RECOVERY.md#answer-after-settled-tools)
use `agent.tool_retry_projection(&selected, turn)?`, `handle.tool_retry_at`
and `handle.claim_tool_retry`. A claim with `tool_turn()` stays on the same
branch. Arm `record_opening_retry` around the original drive and around
the claimed drive with the matching guard. Never use an opening claim
or replay Tools when the adapter declines `round_retry_projection`.
`store.pending_startup_retries(&actor)?` discovers only opening candidates;
revalidate each original reader, head, access generation and live projection.

- `handle.chat_budget_status()?` reports private unmixed Session and Agent
  balances. A final blocked row can describe a shared limit, never its totals.
  An unknown remainder is not zero. Renewal timestamps are Unix microseconds.
- A trusted execution owner can bind one open credit hint with
  [`FundingMonitor::arm(&owner, &handle, &hint, source)`](../../src/provider_funding.rs).
  Supply the original selection and profile in `FundingSource` plus a
  never-reused `account_epoch` for this exact external account and
  continuous read authority. A profile name or key reference isn't proof.
  For each separately authorized GET to `profile.funding_endpoint()`
  (stock DeepSeek or OpenRouter), call
  `monitor.observe(&handle, &hint.id, source, reply)?`. Serialize with
  Stop and grant changes; `disarm()` on either. Never accept client or
  model attestations. The monitor retains one decoded reading, not keys
  or response bodies. A fresh depleted-to-funded pair uses the existing
  `owner.provider_replenished` writer check. Errors or scheduling disarm it.
  This can schedule an opening under explicit autonomous, retry-last and
  unknown-dispatch consent. It neither settles the previous hold nor claims
  the next attempt. A provider reset, Stop, current authority and budgets
  still bind. No stock balance polling or inference probe.
- `schedule_run_due_sweep` drives distinct schedules at one cutoff. Use
  `pipeline_next_due_prepared` with the exact occurrence, not a bare Run ID.
  A resident child driver rechecks the original allocation, selection and
  wake issuer and grant. Use `store.live_delegation(&actor, session, branch)?`
  for preflight only. After worker loss,
  `store.inspect_interrupted_subagent(&actor, id)?` returns the original
  allocation, last budgeted Turn, unsettled invocations and mailbox receipts.
  A replay of a foreground constructor may return its proven original
  completed answer, not a later Turn. Neither path restores the worker.

See [durable retry policy](STATE.md#phase-12--schema-3-amendment--first-class-durable-operations-and-retries).


---

## Model-directed read and trusted Bash waves (R9 follow-up)

AgentBuilder::tool_policy(ToolPolicy) now defaults to resource ceilings of 16 concurrent reads/Bash Process effects and model-driven selection, with an absolute bounded maximum of 128. Model scheduling is signaled by optional per-tool boolean parallel:true, never an authority grant; omitted/false means serial. The same host-owned ToolPolicy and portable TurnMachine enforce absolute source grants, durable intent-before-effect and ordered factual receipts. Agent::set_max_parallel_reads and Agent::set_parallel_bash remain trusted SDK-level constraints; default Bash concurrency does **not** grant Bash execution, which still requires an explicit trusted host tool grant.

Source grant/actor/site/epoch and provider binding are rechecked after durable intent and before results are disclosed. Results and after_tool hooks are processed in proposal order. The canonical full/minimal native CLI uses --tools-parallel model|off, --tools-parallel-limit 16 by default and optional stricter read/Bash limits. Current native read schemas expose parallel:boolean for read, ls, grep and bread, and the trusted Bash/PowerShell schema also exposes it; mutations are serial
barriers. Current native schemas additionally expose dotlink's shell input
options, conditional atomic write preconditions and bounded discovery knobs. Earlier builds also advertised a separate find tool; recursive ls supersedes it. The alloc-only kernel still has zero Tokio/OS dependencies; aw-embedded stays explicitly host-driven and sequential. Result bytes are apportioned across the existing 1MiB context/trace cap and are explicitly marked truncated rather than rejecting all 16 small calls because of imaginary maximum-size outputs. See [accepted history](../archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md).

---

## R8 real shared portable Agent turn — std and embedded (2026-10-10)

The full and JSONL-minimal standard aw Agent now enforces the exact bounded aw-agent-kernel::turn::TurnMachine for model-round ordering, duplicate tool-call IDs, whole-batch admission, journal-before-effect, current authorization after journal, receipt-before-continuation and unsafe-effect reconciliation. Its Agent::portable_trace() exposes the last turn's data-free ephemeral Event sequence for diagnostics/conformance; it never restores or persists permissions or model context.

A separate aw-embedded crate (--no-default-features --features alloc) is a real host-driven no_std+alloc adapter using **the same** TurnMachine, not a clone of the hosted loop or another ToolPolicy/credential engine. The host supplies exact actor/site/source/effect Grant, schema validation, authenticated model transport, synchronous tool callbacks, secure nonce, monotonic clock and durable append+flush; it explicitly advances start/model_step/tool_step and receives typed Progress, errors and bounded messages. Model/typed-tool work cannot begin on construction. Missing clock, entropy, journal or tool grant fails closed; unknown/write/process intent requires inspection after an ambiguous failure. The host must enforce timeouts inside its blocking port callbacks.

Independent aw-embedded-example is a no_std fake firmware consumer that executes an actual provider→tool→receipt→answer turn. the removed aw_r8_embedded_smoke helper compiles both core-only and alloc cuts for wasm32v1-none, links the final no_std module with a **temporary host-owned allocator/panic handler**, checks that it imports **zero functions**, and runs that module in Node WebAssembly. crates/aw-agent-core/tests/portable_embedded_parity.rs compares an independently driven embedded event trace with an actual standard Agent provider/tool/journal invocation and checks failed receipt no-replay. Tested compiler/target and module digest are reported separately; neither these tests nor static musl establish a production native ELF/C-ABI/cross-toolchain firmware certification. No std/Tokio/HTTP, SecretStore, SQLite or libc import is added to the kernel or embedded crate.

See [accepted history](../archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md) and [independent no_std host example](../../examples/sdk-embedded/README.md). Hosted MCP/provider/UI/Session capabilities remain standard Rust; optional firmware work is tracked separately.

---

## Current R1 portable capability kernel (2026-10-09)

aw-agent-kernel is a core-only no_std library with an optional alloc tier and std as its default. It defines bounded borrowed capability descriptors (name/source kind/host-issued epoch/effect), immutable catalog validation and exact actor/site/source/revision/effect grants. The existing std aw-agent-core ToolRegistry and ToolPolicy consume **the same kernel predicate** for trusted-host and externally sourced Tool registration. This does **not** make aw-agent-core no_std; Tokio remains the standard async host.

Trusted Rust hosts may call Agent::register_source_tool(tool, ToolSource) without granting it. Agent::permit_registered_source_tool(actor, name, expected_source) grants only the exact registered origin/epoch/effect and current site; Agent::revoke_registered_source_tool removes that grant for subsequent work. Regular AgentBuilder::tool and register_host_tool remain explicit trusted-host actions. Source names and metadata never grant permission. ToolSpec is frozen when registered and used for both model disclosure and pre-effect receipts.

The independent `aw-kernel-embed-example` is a core-only capability consumer; `aw-embedded-example` separately drives the shared alloc TurnMachine. Neither example grants production host capabilities.

## R5a MCP SDK integration (2026-10-09)

Standard Rust consumers can depend on aw-mcp as an optional external-tool host layer. The official rmcp 3.5.0 client handles stdio/Streamable HTTP 2026/2025 negotiation, while aw-agent-core remains the only Agent ToolRegistry and effect/journal executor. aw_mcp::Options::parsed validates explicit server/grant selection; aw_mcp::inspect returns bounded ungranted names; aw_mcp::attach registers remote Tool objects through Agent::register_source_tool and permits only exact host-selected grants through Agent::permit_registered_source_tool. Local JSON Schema validation occurs before every tools/call; non-text/interactivity require future media adapters. All rmcp/transport/Reqwest crates remain std-only, never dependencies of core-only aw-agent-kernel. See [accepted history](../archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md).

## R5b deprecated SSE transport SDK boundary (2026-10-09)

aw-mcp::Options adds --mcp-sse for explicit old MCP 2024-11-05 two-endpoint compatibility. The transport-only bridge feeds standard rmcp AsyncRwTransport and ClientLifecycleMode::Initialize with protocol version V_2024_11_05. The canonical Agent ToolRegistry/authorization/journal remain unchanged. Untrusted server-announced POST URIs must match scheme/host/port; transport/HTTP/TLS/stream tasks stay entirely in standard Rust aw-mcp. R5a modern HTTP and stdio remain independent and neither retries uncertain effects. See [accepted history](../archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md).

## Hosted Session workers

Direct `Agent` calls require no launcher. With `aw-host/worker`, the trusted
host can supply a private launcher for a compatible Agent:

```rust
use aw_host::execution::session_process::SessionProcess;
use std::sync::Arc;

// Absolute path to a matching, trusted worker image. Share capacity, not leases.
let launcher = Arc::new(SessionProcess::new(executable, false)?); // process only
agent.set_session_executor(Some(launcher.clone()));
```

The CLI server commands use private processes by default. The stock
`aw` image supports [native and selected external Tools](../plans/shared-agent-apis/EXECUTION.md#current-support).
For linked Tools, dispatch `run_worker_with` before normal startup in your
executable. Install the same validated contract at both ends. A Tool closure,
live grant or journal cannot be sent to a worker. Keep provider credentials,
approval and authoritative settlement with the host.

Use [the Session example](../../tests/session_residency.rs) for private
workers, reviewed native effects, typed State and independently placed
stateless Reads on either a direct or a resident Agent. Bind prepared
independent routes with `bind_route` before activation. Use
[the group example](../../crates/aw-host/tests/component_workers.rs) for
explicit sharing. A shared process also shares its failure boundary.
A Tool bound with `Placement::per_agent` owns a private team: use a new
builder and binding for each Agent. `fresh_execution_identity()` rejects
those registrations instead of silently sharing them.

Optional [resource domains](../plans/shared-agent-apis/RESOURCES.md) charge
private processes to the originating Session, including local shell/Graph
Jobs even when the owner launches them. A reusable `SessionProcess::resources`
policy creates a new allowance on `fresh_execution_identity()`. Pass
`agent.session_executor()` to a child only to retain the **same** allowance.
For independent placements prepare a new plan. Supply the executor **before**
attaching local MCP peers. A mismatched private process domain is rejected.

```rust
use aw_host::execution::{Execution, ResourceDomain, Resources, Supervisor, Worker};

let workloads = ResourceDomain::new("memory-max=6GiB,tasks-max=512".parse()?);
let session: Resources = "memory-max=1GiB,cpu-quota=200%,tasks-max=128".parse()?;
let worker = Worker::process().resources("cpu-quota=100%".parse()?)?;
let supervisor = Supervisor::new().support(worker.clone());
let owner = supervisor.cohort().session(binding); // trusted AgentExecutionBinding
let plan = Execution::per_session(worker)
    .in_domain(workloads.clone())
    .resources(session);
// Supply the actual pins and use bind_route for independent Tools.
let prepared = supervisor.prepare(&plan, &[], &owner)?;
let budget = prepared.resource_domain().unwrap().clone();
budget.prepare()?; // optional eager host preflight
// After launch, budget.usage()? reads the whole tree.
```

For a private launcher without a placement plan, use
`SessionProcess::new(executable, false)?.resources(session)?`.
`agent.resource_domain()` exposes the live aggregate. A shared worker's
limits cover **all** its lanes. A plugin can select a collective budget
with `ProcessPlugin::resources` before declaring its exact support.

Rust callers constructing `ToolContext` directly must supply
`resource_domain` (`None` for an unconstrained root). Forward the original
handle to descendants. Use `PreparedPipeLaunch::inherit_resources` for
a host launch. Never reconstruct a budget from Tool arguments. Inspect
`PipeProcess::resource_usage()` or the final `ProcessReceipt::resources`
without changing the original stop or retry decision.

One lazy broker runtime per host process reserves up to 32 worker processes
and 128 lanes across private Sessions, Agent groups and compute teams.
`with_capacity` can impose a tighter Session budget. Share a launcher across
controllers. Call `agent.retire_session_worker().await?` when retiring a
quiescent Session; private retirement waits for reap, group retirement for
the member close acknowledgement. Drop initiates retirement without waiting.

Let an admitted Turn settle after signalling cancellation. Dropping its
driver instead leaves the Session fenced. If `agent.residence_lost()` is
true, inspect the original Run; resetting history or changing the launcher
does not reconcile effects or authorize a retry.

## Hosted Agent and journal boundary

The core owns tool-free summary execution and ordered context; the store owns source plans, immutable artifacts and exact application. Account/identity and personal-device boundaries remain explicit. The core contains no HTTP, SQLite, filesystem or renderer implementation.

For a tool-free side question or generated title, call
`agent.run_auxiliary(&selection, AuxiliaryPrompt { kind, prompt, max_output_bytes, timeout }, &journal, cancel)`.
Supply the original auxiliary journal for the target. SQLite checks the Agent’s
original Project at admission and before releasing an answer. Fixed Prompt hooks
see authorized public context before intent; selected hooks run after admission.
Cancellation during preparation creates no attempt. Even without hooks, a complete
reply must pass the original journal’s disclosure check before settlement. If access
was withdrawn, the executor withholds the text and retains reported usage. Check
`AuxiliaryResult.outcome` before using the text. If cancellation arrives during a
successful `finish`, the caller gets `Error::Cancelled` but the receipt is complete:
inspect it rather than retrying. Title publication is separate.

A private host can capture `agent.live_auxiliary_context(&selection)?` before starting a foreground Turn. The handle borrows the committed history through a weak reference and pins the effective provider selection. At the original Turn's `Started` event, bind an `aw_store::AuxiliaryJournalHandle::for_active_turn` to the same Session handle, native Turn ID and provider identity. Run a side prompt with `live.run(original_prompt, side_prompt, &journal, cancel)` while the Agent is busy. Supply the admitted foreground text. For another question on the same source, `journal.new_attempt()` gives it a separate operation ID at admission. The side attempt uses committed public history and that text, omits pending context for future Turns, and records its provider usage separately. The web owner checks the original source before returning a cached answer. [Stock owner](../../src/web/side.rs)

A retained SQLite journal does not reserve the Project. Starting a Turn or admitting another model call, Tool intent or argument revision requires the Agent's original Project to remain active. Withdrawal does not cancel work already started. Record its factual result on the original journal.

Policy admission uses the caller's authenticated grant and the host's deterministic rules. After replay lookup, use `SessionStore::policy_admission_context` to read the submitter and writer epoch for an exact Session and branch. Fresh claims, live approvals, consumption and new remote Starts require the active Project and the original running Turn's writer epoch. A replacement writer cannot adopt the Turn. Exact replay reads the original receipt without authorizing new work.

For local or delegated dispatch, call `SessionStore::policy_admission_consume_once` with the observed decision under the live ToolBinding guard. Only the winning executor may proceed. `policy_admission_consume` can return a previously consumed receipt; that is not permission to execute.

A legacy full consumption without a remote Start can complete its first Start only under the original policy, grant, route and participation. A compact receipt cannot authorize it. Once committed, recover that Start by its original attempt ID; a new attempt ID cannot repeat the ToolCall, even if receipt compaction failed.

Historical model-backed policy facts retain their original state for inspection. An application that wants model advice can request an ordinary Agent Turn and present the answer to its own decision maker. An Agent answer grants no permission to act.

## Phase 11 — same API shape, tighter boundaries

Phase 11 preserved the then-current headless Agent/provider/tool/journal architecture and wire/schema versions. The [accepted history](../archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md) adds sticky sink errors, post-intent account/source revalidation, summary invocation consistency checks and post-hook publication revalidation. A callback rejection now remains a failure even if a custom Provider incorrectly ignores it. Chat invocation records can report `stream_rejected`; do not interpret that as completion or verified billing. Summary failures expose no partial candidate.

Standalone SummaryExecutor registrations now obey the same extension name/count/uniqueness rules as AgentBuilder. Invalid/duplicate names that previously slipped through the standalone path now fail at construction. Compiled hooks/providers/journals remain trusted code, not a sandbox; denying output cannot undo external effects.

No SQLite, HTTP, filesystem, IPC, browser, new model loop or credentials are added to aw-agent-core. The new validation/CI utilities are development tooling, not native startup dependencies. Run `cargo test --locked -p aw-agent-core --test hardening` on a real host. See [SDK verification](../plans/shared-agent-apis/TODO.md#tests-and-verification) for executed checks and limits.

## Phase 10 / 0.11.0 — summary and ordered-context SDK

Core context dependencies provide SHA-256 utilities, not a database/HTTP/UI implementation.

`ContextBlock` identifies Import or Compaction and its insertion index, source node/artifact, text and exact dependency refs. `HistoryState` version2 retains completed/unsuccessful attempts and ordered blocks; legacy version1 must contain no blocks. The host obtains an authorized projection from the store, never from client-authored grant metadata. `TurnJournal` adds defaultable `validate_context`, `prepare_context` and `requires_output_gate` hooks; the SQLite journal implements source/account checks, one-shot consumption and derived-output fencing.

`SummaryInput` describes an immutable store plan, focus, materialized evidence, complete dependency manifest and bounds. `SummaryExecutor::execute(selection, input, journal, cancellation)` uses the **requester's** permitted account; it invokes no tools and no main Agent prompt. `Agent::summary_executor()` carries the existing trusted extensions. `Extension::before_summary` defaults to the before-prompt gate on the focus; `after_summary` can deny candidate publication. Native hooks are trusted and cooperative, not isolated arbitrary plugins.

`SummaryJournal::{authorize,begin,finish}` commits intent and outcome separately from conversation nodes. `InvocationContext.purpose` defaults to Chat and has a Summary variant binding the exact message digest and sources. Embedders adding explicit struct literals must set purpose; use the source examples and pre-1.0 migration notes. Provider and journal implementations must not infer cross-source permission from the presence of a destination ID.

Store APIs: `context_target`, `context_prepare`, `context_plan`, `summary_journal`, `context_generation_status`, `context_operation`, `context_manual`, `context_artifact`, `context_apply`, `context_application`, `context_pending`, `context_discard_pending`, and owner-only `context_grant_read`. Plan/operation/artifact types and `PrepareContext`, `Selection`, `ApplyContext`, `ApplyMode` are re-exported from `aw-store`. Applications perform SQLite management off the async renderer. After a summary, reload current history/next ID before another ordinary Agent prompt.

```sh
cargo run --locked -p aw-context-example
cargo test --locked -p aw-agent-core --test context_flow
cargo test --locked -p aw-store --test context_flow
```

The [independent consumer source](../../examples/sdk-context/src/main.rs) is a complete fake-provider/in-memory-SQLite example without the CLI/server. [Detailed contract](CONTEXT-FLOW-IMPLEMENTATION.md) and real-binary host harness define the required real-host evidence. None of these Rust commands were executed in the authoring environment.

## Libraries and boundaries

| Crate | Responsibility | Excludes |
|---|---|---|
| `aw-identity` | Bounded validated internal roster and qualified principal names; not a login or permission check. | Agent, HTTP, SQLite, filesystem, Tokio and UI. |
| `aw-agent-core` | Sole model/tool loop; accounts and extensions; journal/events; InvocationContext and delegated-adapter declaration. | HTTP, files/processes, SQLite, IPC, UI and provider keys. |
| `aw-providers` | Concrete Ollama/OpenAI-compatible local HTTP/config/secret resolution. | UI/store/remote key upload. |
| `aw-inference` | Explicit Bridge/DeviceWorker, mutual link auth, finite grants, private ledger and stream schema. | Concrete HTTP providers, model tool execution, SQLite, UI. Includes deliberate local file/Unix I/O. |
| `aw-client` | Typed same-UID owner client and bounded framing. | Agent loop, provider config, tool execution, database and renderer. |
| `aw-tools`, `aw-store` | Existing explicit effects and durable owner history. | Secret restoration from transcript. |
| `aw-workspace` | Pure layout/editor model. | Execution/transport implementation. |
| `aw-git`, `aw-terminal`, `aw-surfaces` | Existing human review/terminal services and controlled surface composition. | Another model loop or inference account resolver. |

`aw-cli` composes these into the same binary. The `device` feature is compiled by default but starts no listener/worker for ordinary inline usage. A headless embedding application can link core without HTTP/device crates, or explicitly supply its own provider and independent journal.

## Identity-aware provider invocation

```rust
use aw_agent_core::{InvocationContext, DelegatedBinding};

// InvocationContext supplied by the native loop, not an untrusted UI field:
// scope: Option<InvocationScope { session_id, branch_id }>
// turn_id, ordinal, identity: InvocationIdentity
// DelegatedBinding { account_id, executor_id }
```

The delegated Bridge requires the original invocation identity through
`Provider::invoke(call, out)`. It refuses a direct call. The actual session journal's `invocation_scope()` defaults to None for old/custom memory hosts; the SQLite handle returns its stable session and branch. The Agent records the existing model-start intent before polling the provider.

`ProviderAccounts::register_delegated(descriptor, adapter)` is a trusted host API: it validates a personal/user-device descriptor, verifies the adapter's declared account/executor match and refuses local-executor labels or replacement accounts. `Provider::delegated_binding()` is a declared native contract, not cryptographic proof. The ordinary register path rejects remote or delegated handles rather than silently treating them as locally held secrets.

Each submitted prompt still uses `ProviderAccounts::select(actor, account, model)` and `Agent::generate` with `.using(&selection)`. A host must authenticate and authorize the actor/session/context first. Shared history and peer co-editing confer no provider authority. Existing normal registration/revocation and before-prompt/tool hooks remain.

## Owner embedding

Inside a running Tokio context, a trusted host can explicitly load a private link, bind the private listener and register its adapter:

```rust,no_run
# async fn attach_personal(mut_agent: &aw_agent_core::Agent, path: &std::path::Path) -> aw_agent_core::Result<()> {
let link = aw_inference::LinkConfig::load(path)?;
let (bridge, listener) = aw_inference::Bridge::bind(&link, mut_agent.actor())?;
mut_agent.provider_accounts().register_delegated(bridge.descriptor()?, bridge)?;
let stop = aw_agent_core::CancellationToken::new();
// A production host retains the stop token and JoinHandle and settles shutdown.
let _task = tokio::spawn(async move { listener.run(stop).await });
# Ok(()) }
```

The adapter has no provider key or endpoint. It enqueues only within a live authenticated device session. A missing/disconnected worker is a failure, not another account. Model/tool effects remain in the existing Agent; the Bridge returns completed proposals, not privileged instructions.

## Device embedding

```rust,no_run
# async fn device(provider: std::sync::Arc<dyn aw_agent_core::Provider>,
#     grant: &std::path::Path, receipts: &std::path::Path,
#     local_profile_digest: &str, socket: &std::path::Path,
#     key_file: &std::path::Path) -> aw_agent_core::Result<()> {
let mut worker = aw_inference::DeviceWorker::open(
    provider, grant, receipts, local_profile_digest,
)?;
let key = std::sync::Arc::new(aw_inference::private::key(key_file)?);
worker.connect(socket, key, aw_agent_core::CancellationToken::new()).await
# }
```

The application injects a locally configured provider, including the requested
output-token cap. When configuring it from `Grant::load`, pass that call's
digest as the last argument to `DeviceWorker::open_pinned` (after the profile
digest). This rejects changed consent before opening receipts. The CLI does
this after checking the [effective model cap](DEVICE-INFERENCE.md#3-finite-local-consent).
It never constructs a provider from incoming link JSON. A custom Provider
is trusted code; the worker cannot prove it honored that cap or where it ran.

A private ledger owns its lock for the worker lifetime. Receipt metadata can be inspected without executing anything. The optional ready observer runs after reciprocal handshake and supplies no prompt, secret or authority; it cannot serve as a policy gate or attest billing. `run_stream` is an advanced confidential-transport/test seam, not permission to put this protocol on unencrypted public TCP.

## Continuation, failure and consumer compatibility

Private provider continuation stays on the device behind a bounded opaque same-turn/public-block handle. It is neither stored as normal history nor leaked as a model explanation. A missing/restarted continuation fails rather than recreating one under another model/account. Context size is rechecked with the restored private data before dispatch.

`InvocationContext` and `TurnJournal::invocation_scope` are additive source APIs. New strict serialization fields/types and new default features are pre-1.0 changes; pin the repository revision. Existing `Turn` usage/outcome remains provider-reported and can be unknown. A Result::Ok Turn can still be Failed/Cancelled/Incomplete. Process/client disconnection does not imply remote vendor cancellation or external rollback.

The independent `aw-inference-example` links core + inference but not app/provider/tools/UI. No arguments initialize no transport. `--run-fixture` explicitly runs an in-memory fake provider plus a private test ledger, never an LLM or an external model endpoint.

```sh
cargo test --locked --workspace
cargo run --locked -p aw-inference-example -- --run-fixture
python3 the removed check_sdk_boundary helper
cargo doc --locked --workspace --no-deps
```

Consult the release-readiness TODO for executed and unfinished gates. [Device contract](DEVICE-INFERENCE.md) · [Protocol](DEVICE-PROTOCOL.md) · [Local owner/client](LOCAL-OWNER.md) · [State](STATE.md) · [Git workflow](GIT-WORKFLOW.md).

## Phase 9 / 0.10.0 — identity SDK and private participant controllers

`aw-identity` adds validated `Roster`/`Participant` names and `internal:<realm>:<id>`. It depends only on Serde/thiserror; no Tokio, Agent, authentication transport, HTTP, filesystem, subprocess or database. `Roster::principal` maps a trusted directory entry; it does NOT authenticate a user. The independent `aw-identity-example` prints a labeled fixture and opens nothing.

The optional application API `aw::web::team::serve(roster, Vec<ParticipantRuntime>, address, stop)` owns the actual invite/cookie gateway. Each supplied runtime must match its roster principal and owned persistent session and have no exposed tools. Set `ParticipantRuntime.model_policy` to trusted host layers for scoped retry settings or `None` to retain the supplied policies. The stock CLI factory supplies no arbitrary extensions or surfaces. Native embedding code remains trusted and is not sandboxed by a roster type.

The core now supports `AgentBuilder::delegated_account(descriptor, actor, owner_executor)` for an explicitly nonlocal personal default. It uses `register_delegated` validation, not an arbitrary execution-location label or fallback provider. `set_model` on that path selects only pregranted models and cannot widen or revive a revoked account. Configured local personal accounts can add models under their original grant; shared accounts cannot. Both use the same model/tool loop.

Per-person controllers have separate `Agent` state and registries while sharing the existing SQLite owner and, where explicitly configured, common stateless HTTP provider clients. Request cookies select the participant before any actor-bound handler; no prompt field chooses identity. History/default account remains private in the first team mode.

```rust
use aw_identity::{Roster, Participant};
let roster = Roster::new("engineering", vec![
    Participant { id: "alice".into(), display_name: "Alice".into() },
    Participant { id: "bob".into(), display_name: "Bob".into() },
])?;
assert_eq!(roster.principal("alice")?, "internal:engineering:alice");
// A name lookup is not authorization to act as Alice.
# Ok::<(), aw_identity::IdentityError>(())
```

```sh
cargo test --locked -p aw-identity
cargo run --locked -p aw-identity-example
cargo test --locked -p aw-cli --no-default-features --features team
python3 the removed phase9_smoke helper --binary target/release/aw
```

These Rust/real-binary commands require host execution. [Team identity](TEAM-IDENTITY.md) · [Protocol](TEAM-PROTOCOL.md) · [Build status](BUILD-STATUS.md).
