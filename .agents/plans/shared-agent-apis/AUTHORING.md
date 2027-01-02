# Designing the AW caller API

[Six designs](README.md#one-conversation-from-the-callers-point-of-view) · [Peer review](#what-the-other-libraries-teach-us) · [Migration and checks](TODO.md#caller-api)

**Design at the review baseline.** This is the common
Rust surface for the six designs, not a seventh runtime. Where earlier
examples show the current API, use this spelling for the migration.
Baseline: `6af45d4c`. Compare with the [current SDK](../../docs/SDK.md),
including [qualified composition profiles](COMPOSITION.md#current-implementation).

## Review verdict

Keep the underlying architecture. Redesign the public Rust API where
incremental additions would leave callers choosing between competing
ways to do the same thing. The goal is:

> **Pi's simplicity, Rig's Rust ergonomics, Goose's composability, OpenAI's multi-Agent experience and Skydive's natural interaction — combined with AW's explicit execution ownership, durable evidence and resource isolation.**

That's a design target. We should earn the claim of superior ergonomics
through actual callers and performance measurements, not assume it from
the design alone.

- **Keep** the one execution driver, scoped Sessions, editable Inputs,
  typed hooks, child placement and native transaction ownership.
- **Change now** the conflicting direct signatures and split answer
  views. Make typed Tools, result selection, exact submission waits and
  human review first-class at their existing owners.
- **Separate** having a conversation from acting on a computer, seeing
  progress from authorizing work, and asking a specialist from changing
  who answers. Use the same identities across those boundaries.
- **Do not add** a mandatory runner, workflow DSL, vector store, shared
  app-state bag, hosted tracing service or device runtime. Leave execution
  routing, business policy, billing and presentation with applications.

### Follow one review through the library

Start with a developer asking *“What changed?”* Each step is useful on
its own. Stop as soon as the application has the capability it needs.

| The developer wants to… | Add only this | What stays the same |
| --- | --- | --- |
| [Ask, stream or show a diff](#the-shortest-useful-program) | An ordered request or a preview sink when needed | One drive and one accepted answer |
| [Use the review in code](#typed-answers-without-prompt-engineering) | A checked `Review` schema | The original Turn, attempts and expenditure |
| [Look up a symbol](#a-small-rust-tool-should-be-a-function) | A Rust function, public projection and explicit grant | Normal validation, cancellation and dispatch |
| [Offer that reviewer to a coding Agent](COMPOSITION.md#typed-specialist-boundaries) | A named binding, optionally typed and placed | The same reviewer and answer contract |
| [Leave and come back](INPUTS.md#wait-for-my-submission) | The original submission reference or operation key | The same request, even if another caller finishes first |
| [Decide whether to apply a change](HOOKS.md#review-pending-actions) | An authenticated decision for the displayed action | The original approval owner, even in a child |
| [Point out the affected control](REALTIME.md#show-guide-or-act) | A bound overlay, not desktop authority | The same conversation, release rules and Stop |

**The outcome.** The reviewer can return a typed `Review` to the
application while the coding Agent sees only its summary. If the parent
then proposes a write, asking for the review did not approve that write.
If the developer closes the window, the original submission still tells
them what happened. They can reopen it, decide on the exact change and
ask the Agent to point out the affected control without giving it the
mouse. None of those steps requires a second execution loop.

See [Ask, show, interrupt, return](README.md#ask-show-interrupt-return)
and [the developer with a researcher and reviewer](COMPOSITION.md#bring-everything-together).
The examples below are alternatives unless explicitly connected.

## The shortest useful program

An application has already chosen a provider. It wants an answer, not a
framework, a database or a thread to keep alive.

Import `aw_agent_core::Agent`. The simplest possible experience:

```rust
let mut agent = Agent::builder()
    .provider(provider)
    .build()?;

let turn = agent.prompt("What changed?").await?;
```

Read the accepted parts, not the accumulated transcript:

```rust
if let Some(answer) = turn.answer() {
    show(answer.parts());
}
```

These are intended caller shapes; identifiers such as `provider`, `report`
and `show` are supplied by the application. They are not compiled examples.

The second prompt on this binding continues the same conversation.
[Offer the Agent as a Tool](COMPOSITION.md#fresh-focused-execution) and
the previous conversation does **not** go with it. Offer the Session
instead to address an existing collaborator.

- `provider` here is a configured capability, not a string. No model,
  account, credentials, network discovery, filesystem Tools, project code,
  history store or background drive selected behind the caller's back.
  Text by default, no Tools without registration, no new grants.
- Keep the entry point in [Core](../../../crates/aw-agent-core/src/agent.rs),
  not the [CLI library](../../../src/lib.rs). Bring in a provider, Host,
  MCP client, schema derivation, storage or media only when used. One
  builder; validate incomplete or conflicting bindings at `build`. Preserve
  explicit-selection-only hosts: no default means no implicit prompt.
- Start a direct drive by polling it. Constructing or dropping an unpolled
  request has no effect. Cancel and drain an active drive; dropping it
  is not a rollback. No required task, event channel, owned parts array,
  runtime registry or boxed builder for the short path. Keep the existing
  single pin of the large driver future where needed for stack safety.

## One way to ask, one kind of result

Make `prompt` the text constructor for the same awaitable request as
`generate`. It is not a second driver. Rust cannot overload today's
three-argument `prompt` with the one-argument sketch. **Replace** the
old signatures together; do not keep an options family.

Add capabilities without changing execution methods:

```rust
let turn = agent.prompt("Explain this change")
    .on_event(report)
    .on_preview(render_delta)
    .cancel_on(&stop)
    .await?;
```

Or submit ordered multimodal content:

```rust
let request = Generate::new(&parts)
    .using(&selection)
    .output(output);

let turn = agent.generate(request)
    .cancel_on(&stop)
    .on_event(report)
    .await?;
```

**One execution driver. One Turn result. One accepted-answer interface.**

No separate method families for streaming, cancellation, configuration
and multimodal execution. If the caller owns a preview, [clear it on
every exit](#stream-without-a-second-run), including an API error.

When the application must establish the source explicitly:

```rust
// Trusted host only. No identity in the model's arguments.
let request = Generate::text(text).using(&selection);
let turn = agent.generate_from(source, request).await?;
```

| Caller | Entry | On successful API return |
| --- | --- | --- |
| Direct text or ordered parts | `agent.prompt(text)` or `agent.generate(request)` | `Turn` |
| Trusted attributed input | `agent.generate_from(source, request)` | `Turn`, explicit selection required |
| Managed queue | `session.turn(&selection).run_next()` | `Option<Turn>`; `None` means no eligible delivery |
| Authorized continuation | `.turn(&selection).resume(&checkpoint, key)` | Original `Turn`, never a new Input |
| Active conversation | `session.conversation(&selection)…open(key)` then `run()` | Interaction disposition; inspect the correlated Turn separately |

One selection per drive. `Generate` still borrows ordered parts, selection
and output contract. Use `.using` on the request, not a second selection
override on the drive. Managed drives derive content and any answer
contract from the exact claimed Input. No direct prompt on a managed
handle. No `send_and_run_next`: a different Input might be first.

**One result across media.** Move the accepted-part view of
[Generation](../../../crates/aw-agent-core/src/generation.rs) onto the
public Turn result. Keep the [existing Turn record](../../../crates/aw-agent-core/src/conversation.rs)
as the evidence projection; move, don't duplicate, its text, invocation
and Tool records. Let `turn.record()` borrow that projection and
`turn.into_record()` explicitly discard ephemeral output. The existing
serialized record stays unchanged. Never deserialize invented media or
claim the old transcript is an accepted answer. The record is for its
authorized owner; a viewer gets a projection, never this raw accessor.

- `turn.answer()` borrows only accepted final-round parts in authored
  order, including a media-only answer. A released text-only answer has
  `answer.text()`; mixed content requires `parts()`, not a silent caption.
  No last-delta, last-message or accumulated-text shortcut. A completed
  record alone cannot reconstitute missing parts or grant disclosure.
- Keep outcome, reconciliation, attempts, reported usage and receipt
  identities inspectable even when there is no answer. Unknown usage
  is not zero. An accepted answer is not proof of payment or permission
  to advance the queue. API errors after commitment must still identify
  the original operation for authorized reconciliation.
- Keep [durable Input](INPUTS.md#one-input-abstraction) for editable
  intent and borrowed [Generate](../../../crates/aw-agent-core/src/generation.rs)
  for one request. At delivery, lower the exact verified manifest into
  the same ordered parts and answer contract. No string round-trip or
  second send just to change APIs.
- Port the existing infallible `generate` observer with an explicit
  `Ok(())` adapter. Port today's fallible `prompt` callback and
  `Generate::deliver` together: route lifecycle events through `on_event`
  and provisional deltas through `on_preview`. Preserve ordering, any
  existing observer-before-delivery sequence and the original failure
  behavior. A caller that needs both may use one adapter over the same
  sink; do not take two simultaneous mutable borrows or emit a delta twice.
  Remove the old delivery setter, not its checks. A failed notification
  is not a failed effect.

## Stream without a second run

The [SDK host](../../../examples/sdk-host/README.md) uses the same preview,
cancellation and final answer path for plain text and an ordered WebM request.

```rust
let result = agent.prompt("Explain the change")
    .on_event(report)
    .on_preview(render_delta)
    .cancel_on(&stop)
    .await;

clear_preview();
let turn = result?;
show_final(turn.answer());
```

- `on_event` is the ordered, fallible owner callback on borrowed lifecycle
  facts. `on_preview` opts into already permitted provisional content via
  the existing bounded delivery path. No raw provider frames, hidden
  reasoning or implicit full-answer buffer. Prefer a borrowed synchronous
  sink with explicit failure over a future per token.
- A required whole-answer gate withholds content until release. The
  preview consumer must tolerate **zero** deltas. A caller requiring
  incremental delivery must be refused up front on an incompatible route.
  Reconcile or clear the preview even on cancellation or API error.
- For an independently paced UI use [Session watch](REALTIME.md#watch-without-driving),
  not an unbounded channel or a second drive. Only a named, authorized
  projection crosses a process. Correlate child progress under the parent
  call without merging their event or authority scopes.
- One optional application observer can derive spans and timing from
  existing Session, Turn, invocation, attempt, Tool call and child edges.
  Preserve per-attempt and aggregate distinctions. Redact payloads by
  default; no required telemetry backend, billing by observation or
  transaction held over callbacks.

### Make failure actionable

Do not force callers to parse error strings or guess whether to retry.
Keep [Core errors](../../../crates/aw-agent-core/src/error.rs), Turn
outcomes and operation receipts distinct. Report the failed requirement
and affected component without echoing credentials, content or private
identities. Give the caller a concrete next step:

| What happened? | What can the caller do? |
| --- | --- |
| Invalid configuration or unsupported combination | Correct the named requirement. Do not change route silently. |
| Conflict, stale proposal or revoked permission | Refresh authorized state. Do not issue a new operation for the old intent. |
| Owner proves the attempt never started | Apply only that owner's bounded retry policy under current authority. |
| Timeout, lost acknowledgement or possible dispatch | Inspect the original key. No generic retry on transport errors. |
| Turn finished without an accepted answer | Inspect outcome, refusal, validation and usage. Do not parse progress as success. |
| Effect settled but delivery failed | Recover an authorized projection, not a second effect. |

For resource owners, fail as early as the information allows: static
binding at construction, route and current policy before disclosure,
live effect checks at entry. A local capability check is not a cached
authorization. Do not add a second dry-run implementation.

## Typed answers without prompt engineering

Compile the schema once. Reuse it across prompts, managed Inputs and
specialists. Preserve AW's existing distinctions between validation
failure, refusal, incomplete output, cancellation and actual expenditure.

```rust
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Review {
    summary: String,
    needs_changes: bool,
}

let review = OutputSchema::of::<Review>()?;

let turn = agent.prompt("Review the patch")
    .schema(&review)
    .await?;

if let Some(StructuredAnswer::Validated(value)) = review.decode(&turn)? {
    display_review(value);
}
```

- `of::<T>()` is an optional Rust schema adapter, not a second validator.
  Return a typed handle to one compiled [OutputSchema](../../../crates/aw-agent-core/src/output_schema.rs).
  Keep `from_slice` for external schemas. No derive dependency in the
  minimal core, no schema generation per call. Use the same handle for
  `Generate::schema`, direct text, a specialist and eligible saved Inputs.
  The binding keeps a cheap immutable schema handle, not a reference to
  stack data after submission.
  Do not ask users to say “please return JSON”.
- Check the actual schema subset, limits, selected codec, combination
  with Tools/history and effective output contract **before** dispatch.
  Derive a portable closed schema, not the generator's unrestricted
  dialect. Resolve only bounded local definitions where lossless and
  reject unsupported recursion or ambiguous Serde mappings.
  Reject unsupported constructs; never silently drop constraints or switch
  to unvalidated text. Pin the contract to the actual Input and attempt.
- `decode` checks that binding and projects the already validated final
  value as `StructuredAnswer<T>`. Preserve `Refused`, `Incomplete`,
  `Invalid` and no answer separately. A local type mismatch is a decode
  error with the original Turn still in hand. No automatic repair request,
  rollback of a paid attempt or replay of earlier Tools. A different
  requested schema is not evidence about the original one.
- Typed output and ordered media are different contracts. Never cast an
  image, progress text from a Tool round, a JSON-looking refusal or a
  clipped result into `T`. The application still decides what to do with
  a valid value.

## A small Rust Tool should be a function

A local read over a caller-supplied, immutable index should not require
hand-written JSON, an async trait implementation or an MCP server.

First declare the input the model is allowed to supply:

```rust
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Lookup {
    symbol: String,
}
```

Wrap the ordinary Rust function and select what the model sees:

```rust
let lookup = tool::read(
    "lookup",
    "Find a public symbol",
    move |cx: ToolContext, query: Lookup| {
        let index = index.clone();

        async move {
            cx.check_cancellation()?;
            index.lookup_public(&query.symbol)
        }
    },
)?
.project(|hit: &Hit| ToolOutput::text(hit.signature()));
```

The trusted host explicitly authorizes this operation for its actor:

```rust
let mut policy = ToolPolicy::default();
policy.permit_host(actor, "lookup", &ToolEffect::Read)?;
```

With that policy, register the Tool:

```rust
let mut agent = Agent::builder()
    .provider(provider)
    .tool_policy(policy)
    .tool(lookup)
    .build()?;
```

Here `index` is a cheap handle to an authorized public snapshot;
`lookup_public` returns `Result<Hit>`. The projection deliberately
does not send every field of `Hit` to the model.

| Keep separate | In this example |
| --- | --- |
| Execution result | The lookup succeeded, failed or was cancelled. |
| Model-visible content | Only the approved signature, within the result budget. |
| Application-visible structured data | The authorized application may use the typed `Hit`. |
| Progress updates | An authorized viewer can see that lookup started or finished without receiving the body. |
| Durable evidence | The original owner records the required facts, not an automatic copy of the index or private fields. |

- Registration is not permission. The default policy has **no grants**.
  Here the application expressly selected this binding's actor, source,
  site and Read operation. Keep real host policy and live scope checks;
  never grant by copying names from discovery. MCP and extension entries
  must keep their original source, never be relabelled trusted-host by
  `.tools(...)` or a child adapter.
- Use a thin adapter over [Tool, ToolContext and ToolOutput](../../../crates/aw-agent-core/src/tool.rs).
  Check name, description, closed arguments and budgets at registration.
  Validate actual joined bytes, duplicate keys, depth, schema and domain
  constraints before dispatch. Derivation is optional; expose the same
  adapter over an explicit checked schema. No second Tool registry or
  function-call protocol.
- A **trusted author** declares Read, not the model or a remote hint.
  This is not a sandbox, a grant, proof of purity, parallel safety or
  checkpoint eligibility. Keep the native reviewed path for writes,
  State, authority-bearing operations, Process and cancellation custody.
  No generic closure fallback from a missing reviewed dispatch.
- Use captured Rust dependencies or a per-Agent factory and the factual
  invocation context. No ambient service locator, downcast bag, or generic
  `Agent<AppState>` infecting the whole API. A capture with private state
  requires a fresh factory for reuse. An in-process closure does not become
  serializable by selecting a worker; require its installed binding or
  reject placement before disclosure.
- Keep **fact, model projection, application detail and progress** distinct.
  Project the typed value once within the original result ceiling. Expose
  richer fields only through an authorized app consumer or existing scoped
  artifact reference, never by default through Events, logs or history.
  Retention is explicit. Keep status, truncation, mandatory receipts and
  unknown effects factual. No automatic Debug/JSON dump on failure.
- Tool failure must not invite a second write. Distinguish validated
  model-correctable input errors, denial, known failure, possible execution
  and a failed projection of completed work. Do not force another paid
  round to render a result for an application: it can consume the typed
  result directly. A Tool cannot declare itself the final assistant answer
  or skip required completion gates.

## What the other libraries teach us

Compared public caller documentation and source, not benchmarks or live
service behavior. The links select the revisions read. A positive example
is not evidence that another project lacks the corresponding safeguard.

| Project | Particularly good at | What AW should learn |
| --- | --- | --- |
| [Pi Agent SDK](https://github.com/earendil-works/pi/blob/fb582c9f461a7b5711aff99d59de29aff4d0be96/packages/agent/README.md) | Minimal execution API, events, steering, extensibility | Keep ordinary execution exceptionally simple |
| [Pi Durable](https://github.com/earendil-works/pi/blob/fb582c9f461a7b5711aff99d59de29aff4d0be96/packages/durable/README.md) | Durable submissions, observation, transactional admission, recovery | Make individual submissions independently addressable |
| [Block's Goose / oi-kit](https://github.com/aaif-goose/goose/blob/9bbd8136fd893031fddde06e3b11a19f8c8e0c77/crates/oi-kit-agent/README.md) | Composable operations, typed Tools, application integration | Make individual capabilities easy to author and integrate |
| [Rust Rig](https://github.com/0xPlaygrounds/rig/blob/6cfc02547defff5a1f74ccf882d4e733b1f61265/crates/rig-agent/src/agent/chat.rs) | Idiomatic Rust builders, typed answers, retrieval, Agent-as-Tool | Eliminate unnecessary serialization and integration boilerplate |
| [OpenAI Agents SDK](https://github.com/openai/openai-agents-python/blob/df3e97e802f79b7c2f63622aa60ddd216af145be/src/agents/agent.py) | Structured delegation, handoffs, nested approvals, local context | Make sophisticated Agent composition feel ordinary |
| [OpenAI Skydive](https://openai.com/index/meet-skydive/) | Continuous interaction, screen assistance, visual guidance, interruption | Distinguish observation, guidance and actual control |
| [GPT-Live](https://developers.openai.com/api/docs/guides/live-delegation.md) | Concurrent conversation and backend delegation | Keep conversations responsive while specialists work |
| [Open Skydive](https://github.com/Anil-matcha/open-skydive/blob/6bfd3c241493bc6109068fadbc0887607bf60f04/src/openskydive/capture/ring.py) and [Freefall](https://github.com/walidboulanouar/freefall/blob/fa158a33c32015ba89e0bc81e23e38678ca09824/src/freefall/live/agent.py) | Visual sampling, overlays, task delegation and user takeover | Incorporate practical realtime interaction patterns |

### Pi: keep the loop small and the submission addressable

- The [coding SDK](https://github.com/earendil-works/pi/blob/fb582c9f461a7b5711aff99d59de29aff4d0be96/packages/coding-agent/docs/sdk.md)
  combines a convenient factory, event subscription and Session disposal.
  Its lower-level Agent distinguishes context transformation from model
  conversion. Keep AW's short path and explicit projections. Closing a
  viewer must not cancel a drive; replacing a binding must not retarget
  the old handles.
- Pi Durable is a separate comparison, not a claim about ordinary
  `agent.steer`. Its `submit`/`wait`, request IDs, transaction-local
  `admit`, watch, fork and child ownership make the API easier to reason
  about after a disconnect. Adopt the correlation, [atomic admission and
  explicit branch cut](STORAGE.md#submit-and-fork-under-the-right-owner).
  Do not adopt automatic recovery of a potentially paid or effectful step.
- [Pi Tool results](https://github.com/earendil-works/pi/blob/fb582c9f461a7b5711aff99d59de29aff4d0be96/packages/agent/src/types.ts)
  distinguish what the model sees from application details and structured
  output. A Tool's result is not necessarily its public representation.
- Keep [message order, retrieval and selection](COMPOSITION.md#discover-before-disclosing)
  separate. A chart or private note may belong in the application without
  becoming part of a model prompt.

### Block's Goose: expose choices without requiring a loop assembly kit

- The [typed Rust walkthrough](https://github.com/aaif-goose/goose/blob/9bbd8136fd893031fddde06e3b11a19f8c8e0c77/documentation/docs/oi-kit/hello-world.md)
  is the useful authoring test: can a developer add one function without
  first becoming an expert in the runtime?
- The [Goose crate example](https://github.com/aaif-goose/goose/blob/9bbd8136fd893031fddde06e3b11a19f8c8e0c77/crates/goose/examples/agent.rs)
  uses Session services and a reply stream. Its current reusable SDK is
  [Open Intelligence Kit](https://github.com/aaif-goose/goose/blob/9bbd8136fd893031fddde06e3b11a19f8c8e0c77/documentation/docs/oi-kit/index.md).
  oi-kit composes operations, inference and effects; approval is a policy
  operation before execution. Keep AW's driver and explicit decision points.
  A caller must not have to get middleware order right for basic safety.
- Borrow the distinction between [advertised instances and leases](https://github.com/aaif-goose/goose/blob/9bbd8136fd893031fddde06e3b11a19f8c8e0c77/crates/goose/src/agents/tool_snapshot.rs)
  and [model versus app visibility](https://github.com/aaif-goose/goose/blob/9bbd8136fd893031fddde06e3b11a19f8c8e0c77/crates/oi-kit-agent/src/tool_visibility.rs).
  Advertising a Tool, allowing an app to call it and authorizing an effect
  are three different decisions. Make ordered, per-call review possible
  without a single blanket approval.

### Rig: favor typed Rust over string conventions

- [Typed prompts](https://github.com/0xPlaygrounds/rig/blob/6cfc02547defff5a1f74ccf882d4e733b1f61265/crates/rig-agent/src/agent/typed.rs)
  combine a decoded value with usage, including billed unsuccessful
  attempts. Keep typed decoding easy, but never hide a retry inside it.
- [Builder retrieval](https://github.com/0xPlaygrounds/rig/blob/6cfc02547defff5a1f74ccf882d4e733b1f61265/crates/rig-agent/src/agent/builder.rs)
  supports dynamic context and retrieved Tools. Apply that distinction to
  authorized evidence and preselected declarations, not a mandatory vector
  store. Rig's [`into_tool`](https://github.com/0xPlaygrounds/rig/blob/6cfc02547defff5a1f74ccf882d4e733b1f61265/crates/rig-agent/src/agent/tool.rs)
  accepts a prompt and returns text; at the reviewed
  revision its generated description includes the preamble. AW requires
  an explicit public description and keeps private instructions private.

### OpenAI: distinguish delegation, handoff and intervention

- [Agent Tools](https://github.com/openai/openai-agents-python/blob/df3e97e802f79b7c2f63622aa60ddd216af145be/docs/tools.md) take structured parameters,
  input builders, nested stream callbacks and output extractors.
  [Local context](https://github.com/openai/openai-agents-python/blob/df3e97e802f79b7c2f63622aa60ddd216af145be/docs/context.md) is not prompt content.
  Preserve those conveniences without implicitly sharing mutable application
  state, approval history or a parent's account with a child.
- [Nested approvals](https://github.com/openai/openai-agents-python/blob/df3e97e802f79b7c2f63622aa60ddd216af145be/docs/human_in_the_loop.md)
  make human intervention accessible without exposing the loop. Bring
  pending actions into one interface, but never combine the authority
  to start a specialist with the authority to approve its writes.
- [Handoffs](https://github.com/openai/openai-agents-python/blob/df3e97e802f79b7c2f63622aa60ddd216af145be/docs/handoffs.md) change who answers.
  [Calling a specialist](COMPOSITION.md#who-answers-next) leaves the
  parent responsible for the answer. [Parallel guardrails](https://github.com/openai/openai-agents-python/blob/df3e97e802f79b7c2f63622aa60ddd216af145be/docs/guardrails.md)
  can allow output or expenditure before a veto. Mandatory AW gates run
  before the particular disclosure, cost or effect they control.
- [Skydive's user guide](https://learn.chatgpt.com/docs/features/skydive.md)
  documents voice, typing, steering and takeover. We did **not** identify
  a public Skydive SDK contract. Compare product behavior, not presumed
  internals. Use the public [GPT-Live delegation](https://developers.openai.com/api/docs/guides/live-delegation.md),
  [live context](https://developers.openai.com/api/docs/guides/live-conversations.md)
  and [computer driver](https://developers.openai.com/api/docs/guides/tools-computer-use-sdk-drivers.md)
  contracts as independent API references. Do not claim that Skydive
  runs on those APIs.
- [Open Skydive's frame ring](https://github.com/Anil-matcha/open-skydive/blob/6bfd3c241493bc6109068fadbc0887607bf60f04/src/openskydive/capture/ring.py)
  and [change gate](https://github.com/Anil-matcha/open-skydive/blob/6bfd3c241493bc6109068fadbc0887607bf60f04/src/openskydive/capture/gate.py)
  illustrate inexpensive sampling. [Freefall's live loop](https://github.com/walidboulanouar/freefall/blob/fa158a33c32015ba89e0bc81e23e38678ca09824/src/freefall/live/agent.py)
  distinguishes drawing, acting and longer delegated work; its
  [client runner](https://github.com/walidboulanouar/freefall/blob/fa158a33c32015ba89e0bc81e23e38678ca09824/clients/core/src/runner.rs) addresses
  takeover during an action batch. These related examples illustrate
  patterns, not independent proof of safety or protocol compatibility.

## What would make this better in practice?

The capabilities must compose independently:

- A standalone application doesn't need a database.
- A managed application doesn't need to surrender its database.
- A specialist doesn't need a separate orchestration framework.
- An isolated Agent doesn't need a different programming model.
- A realtime conversation doesn't need a different Agent implementation.
- A typed Tool doesn't need a protocol server.
- A production deployment doesn't need to sacrifice authorization guarantees for convenience.

Use [public caller checks](TODO.md#caller-checks), not a feature count.
A new caller should be able to add cancellation without changing how
they get the answer, make a Tool from an existing function, submit and
later find one exact task, and move from “show me” to “help me” without
granting desktop control. A managed host should be able to do all of
this without a second journal, scheduler or model loop. If either caller
must bypass an owner to make the example work, fix the API before landing.
