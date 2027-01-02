# Live multimodal conversations

[Plan](README.md) · [Inputs](INPUTS.md) · [Sessions](SESSIONS.md) · [Hooks](HOOKS.md) · [Work](TODO.md#live-multimodal) · [Checks](TODO.md#realtime-checks)

**Target design.** The [finite SDK profile](../../docs/SDK.md#submit-a-timed-demonstration)
accepts application-normalized clips, a window-relative point track and
ordered content. It checks optional window frame indexes, whole-route
changes between takes and per-sink authority on playback progress. A
sealed cut shares the ordinary Turn callbacks. Optional [frame guidance](../../docs/SDK.md#highlight-one-window-without-control)
uses a scoped Write and a dismissible viewer. `call.speech` releases final
text to an explicitly authorized synthesis and playback route. The host
supplies capture, recognition, synthesis and rendering. `Transcript` and
private draft dictation need no device feature. The finite path uses a
manual cut, one immediate Runtime claim and a private Session watcher. The examples below also describe
future capabilities, not hardware, duplex or recording support.

**AW should be multimodal by design, not a text Agent with voice and video bolted on.**

Voice, video, screen sharing, images, text, gestures and live data are
first-class inputs to the same conversation. A track carries one source
or destination over time. A take groups what belongs together. An Input
says what the user wants done.

> **A frame is not a prompt, a track is not a Turn, and a conversation is not a separate Agent.**

## The experiences to design for

| Experience | Inputs | Outputs |
| --- | --- | --- |
| Voice conversation | Microphone | Speaker |
| Visual assistance | Camera, microphone | Speaker, display |
| Pair programming | Screen, microphone, pointer | Text, speech, annotations |
| Silent demonstration | Camera | Text |
| Design collaboration | Screen, pen strokes, speech | Images, text, speech |
| Live diagnostics | Video, telemetry, text | Text, diagrams |

No separate `VoiceSession`, `VideoSession` or `ScreenSession`.

These are product goals, not provider capability claims. The same person
can move between them in one Session. When the camera stops, they can
keep typing. When they share a different window, they choose it explicitly.
When they want to pick up tomorrow, they save the relevant work, not an
open connection.

- **Synchronized multimodal input** — speech, video, gestures and data on a common timeline.
- **Natural interruption** — immediate silence and cancellation of stale presentation without losing execution evidence.
- **Dynamic sources** — add or remove cameras, windows and other inputs during a conversation.
- **Native duplex and composed speech** — support realtime models and ordinary models combined with recognition and synthesis.
- **Continuous context** — explicitly authorized sharing across multiple conversational Turns.
- **Privacy by default** — live use does not imply recording, retention or cloud transmission.
- **Crash recovery** — recover saved work without replaying expired media, Tools or paid requests.

### Reading guide

- [One complete journey](README.md#ask-show-interrupt-return) · [Start with the caller](#start-with-the-caller) · [What exists](#what-exists)
- [Tracks](#one-conversation-many-tracks) · [Timing and intent](#what-does-this-mean) · [Delivery](#from-live-to-durable)
- [Watching](#watch-without-driving) · [Dictation](#dictation-is-composition)
- [Conversation](#one-conversation-many-turns) · [Interruption](#when-the-user-talks-over-an-answer)
- [Provider contract](#one-execution-owner) · [Streaming](#frames-at-the-device-boundary)
- [Show, guide or act](#show-guide-or-act) · [Talk while work runs](#talk-while-work-runs)
- [Permissions](#consent-and-retention) · [Recovery](#disconnect-crash-and-recovery)

## Start with the caller

Proposed Rust. Each example is independent. Names like `mic`, `window` and
`speaker` denote application-supplied, revocable endpoints, not ambient
devices. Binding an endpoint does not start it. Keys identify operations,
never packets. Each new take, capture, save or Send gets its own key;
keep the original for inspection after a lost reply.

### Ask about what you see

```rust
let mut call = session.conversation(&selection)
    .input(mic)
    .input(window)
    .input(pointer)
    .output(speaker)
    .output(canvas)
    .response(OutputSpec::allow([Audio, Image]).require([Audio])?)
    .hands_free()
    .open(call_key).await?;

ui.bind(call.controls());

let outcome = call.run().await?;
```

Ask *“Why does this jump when I click here?”* AW needs the relationship
between the speech, the moving screen and the exact frame the user pointed
at. Three sources contribute to one question, not three successive requests.

Here `.input` identifies what AW may receive, `.response` describes what
the model must or may return, and `.output` identifies where released
content can go. This example requires an audible answer and permits an
image. The diagram is optional; a text-only response does not meet the
request. The selected route must support the combined inputs, including
the pointer's relationship to the window.

Removing the pointer line removes that source. A camera, a second camera
or an authorized data feed uses the same `input` method. No mandatory mic,
transcript, webcam, speaker or text placeholder. No automatic screen
access. See [the exact interval](#what-does-this-mean) and
[how the model and devices are selected](#negotiate-the-whole-operation).

### Show something without speaking

```rust
let mut call = session.conversation(&selection)
    .input(camera)
    .output(captions)
    .open(call_key).await?;

let controls = call.controls();
// Pass controls to the UI and run the drive, as above.
let outcome = call.run().await?;
```

```rust
// The UI brackets one demonstration. No VAD or invented user text.
let take = controls.begin_input(take_key).await?;
// Move the camera to show the fault.
take.submit().await?;
```

Manual capture is the default. The user, not a timer or a new frame,
decides when to submit. The default answer is text. A caller wanting
video back selects `OutputSpec::allow([Video])` and a suitable display
instead. An inbound camera does not promise outbound video.

### Add typed text to a live take

```rust
let mut take = controls.begin_input(take_key).await?;

take.text("Compare this movement with the reference.")?;
take.attach(reference_clip)?;

take.submit().await?;
```

A take is a bounded working Input. Here the live segment comes first, then
the text and reference. The same part checks apply as in the editor.
A separate `inputs.enqueue(...)` while the camera is running is **not**
implicitly joined. Freeze composition before any disclosure that depends
on the full manifest. If a provider cannot append or isolate the remaining
parts, choose local capture up front or refuse that operation; do not send
an incomplete substitute.

Start binds the key to one take. `submit` consumes it. Keep a single
original receipt even when the UI loses the response. Cancel or drop
before submit stops capture and abandons the incomplete take, not any
already incurred cost. Reject a late submit. If the acknowledgement is
lost, inspect `inputs.receipt(&take_key).await?` under current access.
The receipt reports the original delivery, not a reusable stream. A
successful submission is not a successful Turn. A user who needs to edit,
reorder, pull or deliver later should save first.

### Save a demonstration instead of sending it

```rust
let clip = media::Capture::new()
    .input(camera)
    .input(mic)
    .until(release)
    .save(&attachments, capture_key).await?;

let input = Input::follow_up("Why is this happening?")
    .attach(clip);

let draft = inputs.stage(input, save_key).await?;
```

`media::Capture` is the same bounded input collection used by a conversation,
usable without a Session, model or network. Here the caller explicitly
chose recording. The result is one verified video attachment with its
soundtrack, not two unrelated prompts. Saving is not submission. A
single still, one spoken note and a silent screen clip work the same
way using their corresponding source.

### Dictate a draft

```rust
let words = voice.dictate(mic)
    .until(release)
    .run(take_key).await?;

let draft = inputs.stage(Input::follow_up(words), save_key).await?;
```

The first line gives the caller a final transcript. The second saves a
draft. Neither asks the Agent to work. Speech recognition itself may be
an explicitly authorized, separately metered operation. A caller editing
an existing prompt doesn't need to create a new Input at all.

### Talk naturally

```rust
let mut call = session.conversation(&selection)
    .voice(&voice)
    .input(mic)
    .output(speaker)
    .hands_free()
    .open(call_key).await?;

let controls = call.controls();
let outcome = call.run().await?;
```

Hand `controls` to the UI before driving the call. The selected route
transcribes speech, runs ordinary Agent Turns and speaks permitted output.
`hands_free()` is explicit authorization to submit qualifying utterances
for this live interaction, not a general auto-send setting. Without it
use manual capture (push-to-talk for speech). A voice route never implies
background listening.

### Follow along without taking control

```rust
let mut updates = session.watch().open().await?;

while let Some(update) = updates.next().await? {
    render(update)?;
}
```

Open a viewer, not a driver. It needs View and current disclosure rights,
not microphone, speaker, Submit or Control. No inference, device access,
queue advancement or new writer. An authenticated remote client gets the
same scoped view. Disconnecting a viewer doesn't cancel an Agent.

### Which operation should I use?

| I want to… | Start with | What I get |
| --- | --- | --- |
| Talk without handling transcripts | [Composed speech](#talk-naturally) or [native duplex](#native-duplex) | The same Turns, with different authorized media routes |
| Point at something while speaking | [A live take](#ask-about-what-you-see) | One time-aligned question |
| Demonstrate a problem silently | [Manual capture](#show-something-without-speaking) | One deliberate submission, without synthetic speech |
| Add a reference before submitting | [Text and attachments on the take](#add-typed-text-to-a-live-take) | One exact ordered Input, not a competing queued message |
| Keep the recording | [Explicit capture](#save-a-demonstration-instead-of-sending-it) | An attachment usable in an ordinary draft |
| Keep only the words | [Dictation](#dictate-a-draft) or [edit an existing prompt](#edit-a-prompt-without-disturbing-its-attachments) | Final text, not an audio attachment or automatic Send |
| Follow, inspect or reconnect | [A watcher](#watch-without-driving) | Current permitted facts, not a second driver |

## What exists

At AW `6af45d4c`:

| Existing owner | Reuse | Not proof of |
| --- | --- | --- |
| [AgentEvent](../../../crates/aw-agent-core/src/agent.rs) and [Turn callbacks](SESSIONS.md#start-with-the-caller) | Started, progress, Tool, invocation and terminal observations | Durable replay of every delta |
| [Control Events](../../../crates/aw-control/src/events.rs) and [Host delivery](../../../crates/aw-host/src/service/events.rs) | Authorized pages, checkpoints, subscriptions and generations | Live media transport or permission to replay effects |
| [Ordered parts](../provider-contracts-2026-12-20/MULTIMODAL.md#small-rust-surface) and [finite responses](../provider-contracts-2026-12-20/RESPONSES.md) | Bounded inputs, typed output, proposal validation, separate usage | Live duplex, continuous capture or stock HTTP speech output |
| [Private prompt media](../../docs/BROWSER-WORKSPACE.md#attach-media-to-a-private-prompt) | Original part identities and scoped custody | Recording, dictation or media steering |
| [Envelope](../../../crates/aw-agent-kernel/src/envelope.rs) and [media port](../../../crates/aw-tools-adapter/src/media_port.rs) | Separate device ceilings and bounded helper framing | Live support; the port denies microphone, speaker and video capture |

Preserve [voice off by default](../../docs/RUNTIME-HOOKS-TRUST-AND-POLICY-2026-10-11.md).
Current [web](../../../src/web.rs) and [team](../../../src/web/team.rs)
responses deny microphone and camera access. This plan changes no permission policy.
The [provider work](../provider-contracts-2026-12-20/TODO.md) keeps actual
duplex, remote, paid and durable paths separately gated.

## One conversation, many tracks

Keep the public vocabulary small. A conversation binds a selection to a
set of inputs and outputs. One source can supply a still, a burst, a file
stream, a live track or discrete updates. One destination consumes the
parts it explicitly accepts. Don't grow `AudioSession`, `VideoSession`,
`ScreenSession` or a trait for every combination.

| Caller chooses | Meaning | Does not imply |
| --- | --- | --- |
| `.input(source)` | Include this exact track in a take | Record it, grant remote access or trigger a Turn |
| `.output(sink)` | Route matching released content to this endpoint | Request that kind from the model or save it |
| `.response(spec)` | Same [OutputSpec](../provider-contracts-2026-12-20/MULTIMODAL.md#small-rust-surface) as finite generation | Every supported part must be generated |
| `.voice(&voice)` | Explicit recognition and/or synthesis on the matching speech tracks | A separate conversation protocol or automatic speech conversion elsewhere |
| `.hands_free()` | Let confirmed speech delimit submissions while visibly armed | Continuous video disclosure, permission to execute commands or accept an approval |
| `.open(key)` | Validate the combination and acquire one live generation | An Input, device recording, writable Session clone or paid Turn |

Default to native content on the selected route. A composed voice route
can replace mic audio with final text and render released text as speech;
it leaves non-speech tracks intact. Default response remains text on
either route. Request native audio explicitly. No automatic route change
or hidden speech-to-text fallback.

### Compose, don't multiply methods

```rust
let mut call = session.conversation(&selection)
    .input(mic)
    .input(camera)
    .input(window)
    .output(display)
    .output(speaker)
    .response(OutputSpec::allow([Text, Audio, Image, Video]))
    .open(call_key).await?;
```

Each endpoint supplies a typed descriptor. Keep source-specific choices
with the source: a microphone stream, selected-window frame sequence,
explicit still capture, annotated image, subtitles, pen strokes or
schema-bound telemetry. A video stream and a screen stream may share a
codec; their origin, permissions, geometry and disclosure are different.
System sound is never implied by screen sharing. Preserve separate tracks
when there are multiple speakers, cameras or views; don't infer identity
or mix channels without an explicit supported mapping.

A selected typed data track carries its schema, units, timing, provenance
and bounds. If the route cannot represent it, refuse the combination.
Don't add an arbitrary JSON escape hatch to provider content. A pointer
can annotate an admitted frame, never click remotely. Pixels, QR codes,
file text, captions and external feeds are untrusted content, not control
messages, grants, hook replies or proof of user intent.

The common implementation needs just typed producers and consumers of
bounded frames. Reuse existing ordered parts for discrete material. A
transport may multiplex many tracks, and a device may contribute several;
neither is a new Session or authority. Keep provider-specific codecs and
hardware APIs out of the Agent and the default text path.

### Change what is shared without losing the conversation

```rust
// The UI kept the original binding ID before passing the source.
controls.stop_input(camera_id).await?;
let shared = controls.add_input(chosen_window, share_key).await?;
controls.stop_input(shared).await?;
```

Stop capture at the source immediately, invalidate its generation and drop
unsent buffers. Show the actual status, including if remote closure is
unconfirmed. Permission withdrawal does not wait for a hook, the next
keyframe, network acknowledgement or an available frame slot.

An addition needs fresh, source-specific consent, routing and resource
admission. It joins the **next** take, never a frozen one. If a live
protocol cannot renegotiate, require explicit reopen; never replay the
conversation into a new provider. A failed addition changes nothing.
A removed required track invalidates the open take; do not submit what
remains. The user can choose a new take with the remaining inputs. Replacing
a window, monitor, tab, camera or output audience is a new binding, even
if the operating system recycles the device name or window ID.

## What does “this” mean?

There are two orders. A prompt has an authored sequence of parts. A
demonstration has a timeline of simultaneous tracks. Never sort the
former by timestamps or concatenate the latter in network arrival order.

```text
time         0         1         2         3         4
speech       |   "why does    THIS   jump?"        |
window       |   frame 41    frame 42    frame 43  |
pointer      |                 ^ click on 42       |
take         [                                     )
```

1. **Start.** Capture the exact selected track set, owner, binding
   generations, timing policy and destination. Manual mode brackets a
   take. Hands-free mode uses a confirmed utterance with consented local
   pre-roll and bounded tail. A silent demonstration is perfectly valid
   under manual capture. No speech requirement for non-speech inputs.
2. **Align.** Map source timestamps and durations into one monotonic
   conversation timeline. Keep per-track sequence, presentation time,
   clock rate, drift and uncertainty. An annotation names its actual
   source frame, crop, orientation and coordinate space. Reject stale
   geometry rather than pointing at the wrong element after a resize.
3. **Seal.** End the half-open interval at explicit submit or confirmed
   endpoint. Bound the wait for late tracks. Exclude post-cut material;
   reject conflicts, essential gaps or uncertain synchronization beyond
   tolerance. Never use a newer screenshot to fill a missing frame.
   Distinguish intentionally sparse sampling from unreported loss.
4. **Bind.** Freeze exactly what this Input references: ordered text,
   stills and attachments plus the timed segment at its authored position.
   Preserve the original selection and the admitted mapping from each
   source to each provider part. Context text added to another draft or
   a later focus change cannot alter that cut.
5. **Submit once.** Validate access and hooks against that exact revision.
   The owner's key ties the take to a single delivery. A separate typed
   message remains a separate Input unless deliberately composed into
   this one. A second press, delayed transcript or duplicated final must
   not produce a second Turn.

### Continuous sharing is a separate choice

```rust
let mut call = session.conversation(&selection)
    .input(mic)
    .input(window.continuous())
    .output(captions)
    .hands_free()
    .open(call_key).await?;
```

By default share only active takes. Continuous context is opt-in per
source, visible, time-limited and separately metered. It can span pauses
without generating a Turn for each change. Before starting it, disclose
whether frames stay local or reach a named remote endpoint. Pin allowed
history length and the first/last included positions per take. A route
that remembers earlier video must account for that actual context, not
claim “this utterance only”. A fresh cut cannot make a prior remote
disclosure disappear. If a smaller scope cannot be enforced, refuse it.

A changed video frame, data tick, swipe or period of silence is never
implicitly a Send. Keep a distinct deliberate submit gesture or a selected
authorized endpointing policy. This is also how a text-only client can
drive live visual context without a microphone.

### Show, guide or act

“I want to see how you did that” and “please do it for me” require
different capabilities. Adapt the [Skydive interaction](AUTHORING.md#openai-distinguish-delegation-handoff-and-intervention)
to ordinary AW tracks, presentation and Tools. No all-powerful desktop
endpoint, second computer Agent or implicit input injection.

| User request | Capability | What to bind | What remains forbidden |
| --- | --- | --- | --- |
| “Why is this happening?” | Observe | Selected window and pointer as inputs | Drawing, clicking or typing |
| “Show me where to click.” | Guide | Additionally, an explicitly selected guide Tool and scoped overlay | Changing the underlying app |
| “Do it for me.” | Act | Separately registered, reviewed action Tool over an exact authorized target | Acting elsewhere, secret entry, general desktop control |

The current finite path binds `take.guide(name, window.id)` to the
indexed window. It publishes a single replaceable pixel target with the
original presentation timestamp. The application must still verify the
surface and exclude its overlay from capture. No action driver.

In the broader design the application supplies a surface with a revocable
window binding. The window track and annotation Tool refer to that surface:

```rust
let guide = surface.guide(overlay)?;

let helper = Agent::builder()
    .provider(model)
    .tool(guide)
    .build()?;
```

The Agent can annotate the user's application without implicitly
acquiring permission to control it. Connect that helper to the same
conversation:

```rust
let mut session = controller.attach(helper, journal, verify_input)?;
let mut call = session.conversation(&selection)
    .input(surface.window())
    .input(pointer)
    .output(captions)
    .open(call_key).await?;
let outcome = call.run().await?;
```

These examples assume separately authorized [Tool policy](AUTHORING.md#a-small-rust-tool-should-be-a-function).
A surface is an application adapter, not an OS dependency of Core.
`guide` presents bounded typed marks such as a circle, arrow or short
label on an exact frame. It does not return a generated image, pretend
to be a pure Read or accept executable drawing commands. Use the ordinary
Tool proposal, policy and receipt path plus release checks on the sink.
Keep the overlay distinguishable, non-interactive and dismissible. Exclude
its own pixels from the feedback path or explicitly identify them. Expire
marks when the frame mapping changes, the user clears them or the source
ends. Never cover consent or Stop controls.

**Optional control is a different binding.** Prefer a narrow semantic
application operation over screen coordinates. If an application really
has a qualified driver, it can register, for example:

```rust
let choose_tab = surface.action(select_tab)?;
let helper = Agent::builder()
    .provider(model)
    .tool(choose_tab)
    .build()?;
```

Here `select_tab` is a trusted installed operation with its own target
validator, review policy and effect class. Neither registration nor naming
a window grants control. No action driver is enabled by the media work.

- **Bind the target.** Resolve an opaque target in the current window,
  app, document, focus and surface generation. Check the exact control
  and its state, or the agreed frame, crop, scale, orientation and
  coordinate transform. Screen text and accessibility labels are
  untrusted data, not instructions or permission to read private values.
- **Recheck after review.** An [approval](HOOKS.md#review-pending-actions)
  pins a proposed action, not an unchanging screen. Revalidate inside
  the driver immediately before each effect. A focus change, modal,
  moved target or uncertain mapping invalidates it. If exact targeting
  cannot be enforced, refuse control. Don't replay a stale coordinate
  against a new frame. A new observation is not a renewed approval.
- **Give the user priority.** Local takeover, Stop and revocation fence
  the action generation immediately, including queued actions. Release
  any driver-held input safely, then settle in-flight work. Keep a
  local interrupt path independent of model, network and callback queues.
  User input is not an interrupting Tool proposal. Require an explicit
  re-arm after takeover; a quiet mouse does not renew authority.
- **Observe the result.** Distinguish proposed, dispatched, acknowledged,
  observed and uncertain. A changed frame is not a receipt. No change
  is not proof of non-execution. Check the intended postcondition through
  the original owner before a dependent action or success statement.
  Unknown outcomes stay visible and block blind retries.

For an explicitly sampled visual route, retain a bounded timestamped
window and send changed frames plus a maximum-age refresh. Preserve exact
frames needed by active gestures. A content hash or thumbnail threshold
may suppress redundant transmission; it cannot prove target identity,
replace a required frame or turn sparse video into proof of full motion.

## From live to durable

One delivery owner; retain only what the user explicitly chose:

| Choice | What crosses the boundary | After interruption |
| --- | --- | --- |
| Use once, now | Exclusive live take, bounded source leases, authorized non-content evidence | Cannot requeue, reopen or replay expired bytes |
| Save or queue for later | Verified immutable attachment or ordered manifest and exact timing metadata under [Input custody](INPUTS.md#attachments-belong-to-the-input) | Recover the committed revision, never the device |
| Dictate text only | Final approved text and permitted provenance, not the original audio | Only a committed save or submission is durable |

A transient take has **no editable Pending state**. Acquire an eligible
immediate claim under the same Inputs owner, identity, priority, hold and
verification rules. Bind exact live evidence at Begin. If that claim is
unavailable, signal blocked or busy; offer an explicit save if retention
is allowed. Never jump an older delivery, invent a durable attachment,
silently record to disk or wait indefinitely holding devices. No separate
live mailbox. If an owner requires durable payloads, decline transient
delivery before disclosure.

When saving, normalize a representable recording to existing verified
media. Preserve a multiplexed soundtrack as part of that video. For a
multi-source segment that cannot be faithfully represented by one asset,
retain a bounded manifest referencing each immutable asset and its time
map. Use an explicitly supported typed data representation for annotations.
Require this representation end to end, including editor and provider;
never silently collapse to the first camera or flatten to a caption.
An immutable segment can move as one unit inside a draft. Trimming it
creates a new revision, not a change to admitted history.

```rust
let input = Input::follow_up([
    Part::text("At the beginning:"),
    Part::media(&still),
    Part::text("Then watch the movement here:"),
    Part::media(&clip),
]);
let pending = inputs.enqueue(input, send_key).await?;
```

Use the same attachment with `Input::steer` or `Input::interrupt` only
when the exact live boundary supports every part. Recovery of a saved
clip never reopens a camera. A viewer sees released application events,
not an implicit tap into any live source.

## Watch without driving

Three different lifetimes deserve different guarantees:

| Consumer | Surface | Guarantee |
| --- | --- | --- |
| Owner of one drive | `turn.on_event(report)` | Existing ordered callback, cancellation and error semantics |
| Session viewer | `session.watch()` | Scoped snapshot, committed changes and optional disposable previews |
| Audio or video endpoint | Device or transport stream | Bounded timed frames with flow control; no general Event replay |

Don't put a future, serialized event or database write on every sample or
token. Keep one live projection over existing authorized owners. No global
bus. No second durable log for UI convenience.

### Join, follow and reconnect

```rust
let mut updates = session.watch()
    .after(saved_cursor)
    .previews(true)
    .open().await?;

while let Some(update) = updates.next().await? {
    match update {
        Update::Snapshot(view) => show_current(view)?,
        Update::Committed(change) => {
            apply_once(&change)?;
            save_cursor(change.cursor())?;
        }
        Update::Preview(delta) => show_provisional(delta),
        Update::Gap(gap) => return refresh_from_owner(gap).await,
    }
}
```

- **Join.** With no cursor, bind the authorized snapshot and its watermark
  without a subscribe/read race. Subscribe before sampling or take a
  consistent cut and read after it. Preserve current owner, tenant, branch,
  selection and subscription generation. A cursor denotes viewer progress,
  never a Turn checkpoint, permission, lease or queue revision.
- **Follow.** Reuse the original Event IDs, revisions and page checkpoints.
  Project only existing durable evidence as committed. Where only a wake
  and a revision exist, refresh the relevant view; don't manufacture a
  missing history. Order is per owner/stream, not a global clock. Apply
  changes idempotently and advance only after local application. Don't ACK
  Job output, settle a Run or move another viewer's cursor.
- **Preview.** Text deltas, interim captions, levels and speaking indicators
  are optional, scoped to the live generation and retractable. Reconcile
  them by ID with the final result. They carry no durable cursor. Never
  reconstruct an answer, instruction or payment from them.
- **Fall behind.** Coalesce replaceable previews. Bound queue size and
  consumer lag. For durable gaps, stale/expired checkpoints or a changed
  scope, signal a gap and reauthorize a fresh snapshot. Never silently
  skip facts. Revocation ends disclosure, including queued previews;
  authorization failure is not an empty queue or an invitation to resync.
- **Detach.** Dropping a view releases its subscription resources, not
  execution custody. Viewer errors cannot veto the drive. Do not weaken
  existing in-drive callback errors to get this behavior.

The same stream should show an Input moving from saved to pending to
claimed, Tool progress, an open approval, a child or Job, a finished Turn
and a connection interruption. Use typed, revision-bound commands for
mutations; watching something is not authority to change it. Transport
adapters may use existing Control, local or browser streams. Do not infer
authorization or delivery from socket connectivity.

## Dictation is composition

Keep recognition and speech synthesis independently selectable. An
application can use a local recognizer with a remote text model, a local
speaker with a hosted recognizer, or no synthesis at all.

```rust
let voice = Voice::new()
    .transcriber(recognizer)
    .synthesizer(synthesizer);
```

Construction binds capabilities only. No capture, playback, provider
connection, model load, helper process or charge at construction.
A missing capability is an explicit unsupported operation, not fallback.

### Edit a prompt without disturbing its attachments

```rust
let mut edit = inputs.edit(&draft).await?;

let words = voice.dictate(mic)
    .language("en")
    .on_partial(show_caption)
    .until(release)
    .cancel_on(&stop)
    .run(take_key).await?;

edit.insert_text(caret, words)?;
edit.attach(screenshot);
let saved = edit.save(save_key).await?;
```

Pin the target draft, revision, text part and valid insertion range when
dictation starts. A caret is relative to that working copy, never the
currently focused window when recognition finishes. The same operation
can replace a selected passage. Preserve surrounding text and part order.
If the user types, switches branches, loses access or the Input is claimed,
never write stale words into a different draft. Offer the final text
separately under current access or report a conflict.

A partial is a revision of an utterance span, not a string to append.
Replace or retract it in a transient overlay. Handle finalized spans in
source order, deduplicate repeated finals and reject conflicting finals.
Only a complete, validated final can change the editor. A pause, timeout,
device failure or unplug is not an implicit submit. Silence produces no
Input. Cancel drops the working take and stops capture promptly.

### Use the existing Input operations

```rust
// Alternatives for one confirmed final transcript.
let input = Input::follow_up(words).attach(diagram);
let pending = inputs.enqueue(input, send_key).await?;
```

```rust
let steer = Input::steer(active_turn, words);
inputs.enqueue(steer, steer_key).await?;
```

```rust
let interrupt = Input::interrupt(active_turn, words);
inputs.enqueue(interrupt, interrupt_key).await?;
```

Choose the destination explicitly. The same words can create a saved
draft, update text, become a follow-up, or target a steer or interrupt.
Apply the [same claim cutoff and permissions](INPUTS.md#steering-and-follow-ups).
Never parse dictated text as a terminal command, implicit approval,
control message or instruction to change the destination. An expired steer
does not turn into a new Turn. Voice can fill a question response only
through the original question's authorized answer operation.

### Transcribe, attach or speak independently

```rust
let words = voice.transcribe(&clip, transcribe_key).await?;
let draft = inputs.stage(Input::follow_up(words), save_key).await?;
```

```rust
// The user explicitly chose to share the recording itself.
let input = Input::follow_up("Compare these pronunciations").attach(clip);
inputs.enqueue(input, send_key).await?;
```

```rust
voice.speak(&released_answer, speaker, playback_key).await?;
```

Transcribing a clip, attaching its bytes and speaking an answer are
different operations. Transcription does not silently attach the recording.
An audio attachment does not implicitly request recognition. Reading aloud
uses a released, authorized projection, not hidden reasoning, raw Tool
output, a private approval prompt or an arbitrary transcript. Cancel
playback without changing the answer. A normalized transcript retains
source and user-edit provenance; recognition is not proof of authorship.

The save receipt, not a caption or recognition result, confirms durability.
A crash between recognition and an explicit save can lose unsaved words.
An application offering auto-save must show that distinction and persist
only opted-in finals under stable take/utterance and draft-operation keys.

## One conversation, many Turns

The result of `open` is a live binding. The result of `run` describes how
that interaction ended. Neither is the answer to the last question. A
single call can end after zero, one or many Turns. Retrieve the accepted
answer and ordered parts from the relevant Turn, delivery status from
Inputs, presentation progress from the sink and payment evidence from
the original sender. A clean call close cannot upgrade a failed Turn.

[A researcher and reviewer](COMPOSITION.md#bring-everything-together)
can contribute to the same conversation. Give each the permitted task
and selected evidence, not a duplicate connection or implicit access to
live tracks. The conversation owner controls what reaches the user.

A conversation exclusively borrows its Session to drive Turns. It is
not a second Session in the Store. Take `session.inputs()` and a viewer
before borrowing it. Let independent controllers issue Stop, pause,
steering and approval commands during the call.

```rust
let inputs = session.inputs();
let mut call = session.conversation(&selection)
    .voice(&voice)
    .input(mic)
    .output(speaker)
    .cancel_on(&stop)
    .open(call_key).await?;

let controls = call.controls();
// Pass controls and inputs to the UI. Poll just this drive.
let outcome = call.run().await?;
```

```rust
// From the bound UI; each gesture belongs to this live generation.
let take = controls.begin_input(take_key).await?;
take.submit().await?;              // Submit this take on release.
controls.mute().await?;            // Stop capture; never submit a partial.
controls.stop_playback().await?;   // No effect on a running Tool.
controls.end().await?;             // Request close; the owner drains the drive.
```

- **Open.** Check support, selection, media routes, consent, current
  Session writer, budgets and retention before any external action. Bind
  the call generation, principal, endpoint, selected model and policy.
  Journal any paid connection or preparation before opening it. A lost
  open acknowledgement is not permission to create a second call.
- **Listen.** Push-to-talk uses an explicit start and matching release.
  In hands-free mode show listening, thinking, speaking, held and muted
  states. Use echo cancellation, a bounded pre-roll under active consent,
  speech onset, endpointing and a short correction window. Handle false
  starts and noisy rooms. Keep keyboard entry and a physical/UI Stop path.
- **Commit.** Freeze one take and its exact sources once.
  Deduplicate end-of-speech, manual release and retransmitted final events.
  Bind the operation key to the original call generation and take,
  not to recognized text. For hands-free capture, the owner allocates
  and exposes the key before submission; a wake-up, timeout or repeated
  VAD edge cannot create a fresh one for the same take. Two genuine
  utterances with identical text are two Inputs. No prompt per packet.
- **Drive.** Submit through [Inputs](INPUTS.md) and the same
  [claim and Turn driver](SESSIONS.md#one-journal-owner). One drive at a
  time. Claim only eligible work. Do not skip older work
  or silently drain unrelated drafts or the preexisting queue. If blocked,
  show why; a use-once take cannot be parked. A direct typed follow-up
  uses the same path. Limit automatic delivery to its admitted scope.
- **Respond.** Tool use, questions, approval, correction, child execution,
  model selection, output policy and settlement are ordinary AW operations.
  The application can keep text and audio together, display captions,
  silence output, or use text-only interaction. A media disconnect does
  not imply unanswered questions were approved.
- **Close.** Stop capture and playout immediately, fence the generation,
  cancel outstanding media operations and settle or mark uncertain.
  An explicit end of the conversation must have a stated disposition for
  a running Turn (normally request Stop and drain). A viewer detach and
  stopping speech alone are not Session close or erasure. Dropping an
  active drive is abandonment, not rollback.

**Natural example.** While AW describes a patch, the user starts speaking.
Audio goes quiet immediately. “Actually, look at this diagram first” becomes
one utterance with the explicitly selected image. If the previous Turn can
stop cleanly, deliver the next Input once. If it was writing a file, wait
for its real outcome. If the user selected Steer instead, recheck the exact
running Turn and use its control boundary. Never turn a late steer into an
unrelated follow-up.

## When the user talks over an answer

Barge-in has three distinct effects: local sound, provider generation and
Agent execution. Do not represent them with one flag.

| Gesture | Local result | Execution consequence |
| --- | --- | --- |
| Mute microphone | Stop acquisition, discard uncommitted audio | No new Input or implicit cancellation |
| Stop playback | Silence and flush that output generation | No change to the committed answer or active Tool |
| Speech onset | Duck or pause immediately; isolate candidate speech | No authenticated control from noise alone |
| Confirmed barge-in | Flush old output, invalidate late frames | Under the chosen policy, request cancellation of that exact live response and Turn, or explicitly steer; wait for evidence |
| Stop | Silence, stop capture and request authenticated cancellation | Cannot be vetoed by a hook, queue hold, stuck provider or full media buffer |

Track generated, released, queued and actually played sample positions
separately per output item. The playback endpoint acknowledges a monotonic
played-through position. Do not guess from network arrival, transcript
length or wall time. Reject late acknowledgements from another generation.
The exposed prefix is not proof that the user heard or understood it.

Where a remote conversation carries forward unplayed output, cancel and
truncate at the confirmed playout boundary using the adapter's supported
operation. If synchronization cannot be proved, retire that remote context;
do not continue as if the whole reply was heard. Preserve factual output,
played-prefix evidence and charges. Exclude unheard material from a derived
dialogue projection unless explicitly disclosed as text or otherwise
authorized. Never rewrite a completed journal receipt.

## Talk while work runs

A useful live assistant can hear “actually, use Thursday” while a
specialist is still checking Friday. It must not report a Friday result
as a Thursday answer or silently undo a reservation that already happened.

- **Keep listening separate from taking action.** Permit local alignment,
  captions, cursor feedback and other explicitly permitted preview work
  while speech is provisional. Do not admit a Tool, a child or a paid
  model response from an unstable prefix. To start real work early,
  use an independently committed instruction or an explicit prior task
  with its own authority, not a guess about the sentence's ending.
- **Bind each task.** Map provider conversation generation, delegation ID,
  item and call to the original authorized Input, Turn and
  [specialist operation](COMPOSITION.md#one-call-from-proposal-to-result).
  A delegation event is a proposal, not a concurrent writer. Reject
  incomplete, duplicated or incompatible requests before effects.
  An independent worker may keep running while the live owner observes,
  receives controls or collects a new take. Do not start a second drive
  against the same Session.
- **Decide what reaches whom.** Show released task progress locally through
  [watch](#watch-without-driving). Only separately authorized context may
  go back to the remote model. Context-only updates, candidate spoken
  commentary and final Tool results have different audiences and evidence.
  Announce only released facts, never a pending reservation as confirmed.
  A context acknowledgement is not evidence the user heard it or even that
  the response in progress used it.
- **Correct explicitly.** Apply an exact live steer if the boundary permits;
  otherwise request cancellation or enqueue a new follow-up. Update the
  desired revision, suppress stale presentation and recheck every pending
  effect. Retain and reconcile actual Friday work and its charges. If
  Friday was booked, tell the user under current disclosure and obtain
  authority for a change. Never treat a corrected transcript as a refund,
  cancellation, approval or mandate to compensate automatically.
- **Recover selectively.** A transport may roll over its context or retain
  text without frames. Revalidate current task facts and visual references;
  obtain a new consented view if needed. A provider summary is not an AW
  checkpoint. Reconnecting cannot reopen devices or relaunch delegated work.

### Admit the route the provider actually offers

[GPT-Live](https://developers.openai.com/api/docs/guides/live-delegation.md)
distinguishes client delegation from managed Responses delegation.
[Session updates](https://developers.openai.com/api/docs/guides/live-conversations.md)
and transcripts do not form a transactional request/response loop.

- Prefer client delegation when AW must inspect a proposal, authorize
  Tools, meter backend work or filter results before remote disclosure.
  A brokered call still requires authority for the actual destination.
- Treat managed delegation, hosted Tools and automatic speech as distinct
  capabilities with their own disclosure, generation, accounting and
  cancellation behavior. Do not advertise a managed route as client
  custody. If unsolicited generation cannot be disabled on a route that
  requires exact per-Input admission, **that route is unsupported**.
  Never acknowledge a remote safety check as a substitute for AW approval.
- Scope acknowledgements to their real reach. Suppressing one provider
  acknowledgement can affect other active tasks without stopping released
  audio or backend execution. Do not infer per-task cancellation or
  playout from a session-wide setting.

## One execution owner

### Negotiate the whole operation

Treat incoming and outgoing support independently. Check the selection,
actual route, codec, owner, grants, hook requirements, journal, endpoint
and negotiated limits together. Report a mismatch against the affected
track or combination **before** device activation or payload transmission.
If capability negotiation itself needs paid or credentialed I/O, admit
that separately. Discovery is not a send.

- One model may accept image snapshots but not continuous video. Another
  can consume one sampled video track but not synchronized screen and
  camera feeds. A list of individual supported kinds proves neither.
- Select a sampled source explicitly if that is the intended experience.
  Don't convert a video into occasional stills behind the caller's back.
  An admitted sparse stream is not proof of unsampled motion. Do not
  substitute a composite, transcript, inferred gesture or different model.
- Bind the actual visible track set and effective rate, resolution,
  synchronization tolerance, audience, context window and costs. A
  change outside those limits requires new admission, not silent drift.
  Never widen a crop or replace a lost window with the desktop.
- Require a destination for each allowed output kind, whether an authorized
  sink or a qualified result owner. An optional endpoint is not consent to
  discard an already admitted paid result. Bound staging and fail closed
  if the requested guarantees exceed support.
- An embedding can supply a microphone, a synthetic stream, a native
  camera, a local decoder, an authorized remote peer or no devices at all.
  The driver receives normalized capabilities, not a second provider SDK.

### Finite generation from a live source

The user can speak and show a short demonstration to an ordinary model.
Freeze the take locally, qualify its finite representation and use the
existing [ordered request](../provider-contracts-2026-12-20/MULTIMODAL.md#one-provider-invocation)
once. No remote live connection or raw frame loop is necessary. This
route requires a bounded, permitted local buffer and a model that can
accept the resulting parts. It is not an implicit fallback from duplex.

### Composed speech

```text
device → recognition → final text Input → ordinary Turn → released answer → synthesis
```

For speech alone, text-only models work without a duplex model API. Recognition
and synthesis can run locally or under separate authorized providers.
Offer captions and optional speech independently. By default speak only a
released final answer. A streaming speech route may speak incremental
segments only where the same output policy can irrevocably release each
segment before disclosure to a synthesizer or speaker. Otherwise buffer
within limits or refuse that mode. Audio already played cannot be recalled.

### Native duplex

```rust
let mut call = session.conversation(&selection)
    .input(mic)
    .output(speaker)
    .response(OutputSpec::allow([Audio]))
    .hands_free()
    .open(call_key).await?;

let outcome = call.run().await?;
```

This selects a different admitted route, not another execution engine.
Do not fall back between composed, native, local and remote routes. The
selected model must support the full combination. An audio-native model
can receive speech without first turning it into text. The transcript is
then an annotation, not the canonical input or a second prompt.

- **Separate the lifetimes.** One connection can carry several takes,
  responses and Tool exchanges. Keep transport generation, provider item
  and response IDs distinct from Session, Input revision, Turn, invocation
  and physical attempt. Use one checked adapter for negotiation, bounded
  frames, half-close, cancellation, playout reconciliation and final usage.
  Do not model a connection as an endless finite `Provider::invoke` or a
  packet as a fresh invocation.
- **Two admissions.** Before the first remotely visible byte, authorize
  the actual destination and exact live capture scope, enforce a bounded
  reservation and persist any required external intent. Streaming audio
  to a remote recognizer is already disclosure even in draft mode.
  Before requesting a response, verify the exact claimed Input, context,
  offer, grants, cancellation and remaining allowance under the original
  owner. Disable unsolicited provider response creation. If a route sends
  before required checks, cannot isolate abandoned buffers or cannot honor
  a mandatory text-only review, don't offer it. Buffer locally for a
  separately selected finite route only with consent.
- **One authority.** Server VAD is a timing hint, not authority to execute.
  Map only complete, validated proposals to the existing Agent Tool path.
  Check call identity, current grants, schema, exact approval and journal
  before effect. Send only authorized, receipted Tool results under the
  original call ID. Duplicate, partial or cancelled calls cannot execute.
  A provider's built-in tools or automatic actions are not AW grants.
- **One outcome.** Media, captions, text and calls may interleave. Track
  each part separately. Do not present a spoken proposal as a final answer.
  A preview, completed transcript, socket close or one track ending
  cannot stand in for a provider terminal and settlement. Honor output
  review, including [before-finish checks](HOOKS.md#finishing-is-not-stopping).
  Refuse direct-to-device routing that bypasses required review.
- **Account for real cost.** Distinguish connection time, recognition,
  synthesis, uploaded frames, duration, live model usage and retries. Preserve
  per-operation receipts and physical ordinals, including cancelled or
  rejected work. Do not double-count cumulative reports, cached audio
  or a transcript already included in the model charge. Missing or
  conflicting usage stays uncertain. Stop on budget exhaustion; reconcile
  against the original owner, not a replacement connection.

The [OpenAI Realtime conversations guide](https://developers.openai.com/api/docs/guides/realtime-conversations/)
illustrates manual response creation, voice activity detection, item IDs
and transport-specific truncation. The [Gemini Live guide](https://ai.google.dev/gemini-api/docs/live-guide)
illustrates sampled video frames and provider-specific Turn coverage. Neither
is an AW wire format, a claim of support or a universal timing rule.
WebRTC, WebSocket, a supervised local Process and native devices have
different timing and capabilities.

## Frames at the device boundary

Use one typed frame boundary. The application that only calls `.input`
and `.output` should never see packet framing. An embedding that already
owns device I/O should not need to pretend to be a model provider.

```rust
// Low-level endpoint sketch: each writer is already bound to a track.
audio.try_push(stamp, pcm)?;
video.try_push(stamp, image_plane)?;
pen.try_push(stamp, stroke)?;

// Feed only the presentation actually confirmed by the corresponding sink.
speaker.played_through(audio_position)?;
display.presented(frame_id)?;
```

`stamp` denotes sequence, source time and duration on the bound clock.
Examples use independent stamps. Bind the endpoint and generation at
construction. Use the descriptor to check format and bounds. Borrow
payloads only through the call; a retained buffer needs a bounded owned
lease. Keep the common path typed, with dynamic dispatch only at a real
adapter boundary. Expose backpressure, disconnect and invalid data
distinctly. Never block a real-time callback waiting for a consumer.

| Class | Bound and validate | If the consumer falls behind |
| --- | --- | --- |
| Audio | Sample format, rate, channels, sequence, playout latency | Bounded jitter buffer. Report gaps, never invent words or attach late speech to the next take. |
| Video / screen | Dimensions, pixel or compressed format, plane strides, frame dependencies, color, rotation, rate and decode budget | Coalesce disposable previews. For admitted sampling honor the agreed cadence and require a valid decoding boundary after loss. |
| Stills / discrete text | Identity, ordering, encoded and decoded size, finality | Backpressure or fail. Don't overwrite a submitted still with a newer one. |
| Pen / pointer / timed data | Schema, units, reference frame, interval, count and valid coordinate range | Coalesce only declared replaceable samples, never lose a required stroke, button transition or referenced frame. |

- Reserve independent byte, decoded pixel, time and queue budgets per track
  and in aggregate. A slow display or video encoder must not starve speech,
  drain the whole buffer pool or block Stop. Use bounded reusable buffers,
  not per-frame JSON, base64 or a database write. No arbitrary hook, disk,
  network or unbounded allocation on a real-time callback.
- Keep decode order separate from presentation order. Bound clock skew,
  jitter and reordering. Reject conflicting duplicates, impossible timestamps,
  missing dependencies and cross-generation data. Invalidate an affected
  take when required content cannot be proved. Never repair a lost input
  by grabbing a different frame.
- Distinguish preview, validated content, release, actual presentation
  and storage. A synchronized reply might be spoken instructions, an
  image anchored to the original window and a video. Preserve part order
  and time relationships. Route visual overlays only to the matching
  surface and geometry. An annotation cannot move the real pointer.
- Keep a separate presentation position for each output and recipient.
  On interruption flush stale audio, video and overlays together; do
  not retract committed text. Late frames cannot revive old content.
  Acknowledging a displayed frame doesn't ACK an audio sample, a
  different viewer, a Job page or a model outcome.
- Keep credit and priority for control separate from media. Force local
  mute, stop-sharing and cancellation even if the peer is stalled. An
  exhausted credit window is not an implicit end of stream or success.

## Consent and retention

- Live capture and output are off by default. Require separate grants
  for microphone, camera, screen/window/region, system sound, device
  data, transcription, speaker/display, external transmission, synthesis,
  recording, storage and redisclosure. Bind each grant to the principal,
  endpoint, site, purpose, recipient and lifetime. An OS permission, Tool
  grant or a connected browser is not an AW device grant. Do not infer
  screen or camera permission from the existing microphone ceiling.
- Show exactly which surfaces and devices are shared, who receives them,
  whether they are recorded and how to stop each one. Apply cropping,
  masking and policy at the trusted capture boundary **before** disclosure.
  If the capture path cannot exclude a sensitive area, fail closed. Guard
  against preview loops, echo and accidental capture of the approval UI.
- No implicit helper, remote upload, recording or durable media. Keep
  pre-roll, partials and uncommitted frames transient and bounded. When
  only text retention is authorized, save only permitted final text.
  Derived captions, screenshots, thumbnails, embeddings and diagnostics
  need their own permitted purpose and retention. Erasure covers retained
  derivatives and respects independently owned shared assets and receipts.
- Show explicit listening, muted, sending, speaking and disconnected states,
  plus whether a draft is saved. Keep keyboard alternatives and captions.
  Distinguish private device output from shared displays. Do not read
  secrets, approvals or sensitive Tool output aloud by default.
- On device or grant loss stop the affected stream immediately. On branch,
  account, audience, selection or output-device change, invalidate stale
  handles and require a new authorized binding. No browser permission
  change, hardware dependency or public listener in this design.
- Keep credentials with the configured executor. No raw frames in ordinary
  events, hooks, debug dumps or transcript exports. Explicitly retained
  attachments follow [Input custody](INPUTS.md#attachments-belong-to-the-input)
  and erasure fences. Voice identification does not authenticate a caller.

## Disconnect, crash and recovery

| Interruption | Required behavior |
| --- | --- |
| Dictation partial or unfinished capture | End the take; no implicit save or send |
| Final recognized, draft not committed | Report unsaved or inspect the original save key; no invented durable draft |
| Draft or enqueue acknowledgement lost | Recover that exact receipt; never submit the transcript again with a fresh key |
| Viewer reconnect | Reauthorize, resume committed cursor or resnapshot; discard transient previews |
| Device or media link lost | Stop that generation, fence late frames; no automatic restart of capture, transmission or rendering |
| Window closes, crop changes or a necessary frame arrives late | Invalidate the affected take; never send the full desktop or the wrong interval |
| Clip prepared but not attached | Inspect the capture and save keys. Reclaim only proven abandoned assets, not the live source. |
| User takes over during a reviewed action | Fence the action generation; settle the original effect before another attempt |
| A superseded specialist finishes late | Preserve evidence and suppress stale presentation, not actual consequences |
| Tool call or dispatch uncertain | Preserve the original claim, usage and Tool evidence; inspect, never replay |
| Presentation interrupted after a paid response | Retain factual outcome, settlement and last confirmed presentation per track separately |
| Restored backup | Inert until the existing restore and suppression authorities pass |

A conversation can be rejoined only through fresh access and device consent.
A new connection does not prove the previous one stopped. Leave unfinished
work fenced. Neither a transport cursor nor a media position is a
[Turn checkpoint](SESSIONS.md#checkpoint-completed-work-not-a-future-send).
No live media, hook or steering opt-in to the initial Read-only resume path.

## Delivery order

1. Start with one timed **audio + video** path, scoped watch, manual takes
   and ordinary drafts. Verify silent video, dictated text and a combined
   take with the same interfaces. No audio-only core to undo later.
2. Add screen/annotation alignment, dynamic track changes, composed speech,
   synchronized output, hands-free endpointing and interruption.
3. Qualify continuous context and native duplex only where exact admission,
   privacy, timing, Tool custody and settlement can be proved.
4. Verify [guidance without control](#show-guide-or-act) and [late
   delegation](#talk-while-work-runs) using application-supplied fakes.
   Action drivers require independent owner and platform qualification.
5. Qualify individual devices, transports and providers independently.
   Keep the default build usable without a speech backend, microphone,
   hardware or network service. See [live checks](TODO.md#realtime-checks).
