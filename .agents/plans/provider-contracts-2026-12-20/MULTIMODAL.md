# Ordered input and output

[Provider contracts](README.md) · [Work and checks](TODO.md#remaining-work) · [Shared Agent APIs](../shared-agent-apis/README.md)

## Decision

A model consumes and produces **ordered content**. Chat Completions is one
wire protocol. Strictness describes the evidence required to accept a reply,
not the type of conversation. Do not ship a public `StrictChat`, one provider
trait per modality, or separate loops for text, images, audio and video.

Support text, image, audio and video in **both** directions, alone, repeated
and interleaved. A specific operation can support less. An image-only reply
is not a failed text reply. A stream of audio plus a transcript is not a
string with an attachment appended. Preserve the producer's content order,
including media-first and adjacent same-kind parts.

### What exists

- [`PromptPart`](../../../crates/aw-agent-core/src/provider/input.rs) already
  preserves mixed input order. [`PromptMedia`](../../../crates/aw-tools/src/media/prompt_media.rs)
  shares bounded immutable bytes. Use those validators, not a second MIME
  table. `MediaKind::Resource` can include video; use the inspected tracks and
  MIME, not the filename or that coarse tool tag alone.
- [Generation](../../../crates/aw-agent-core/src/generation.rs) supports
  ordered input and complete, validated media writes in memory. Text deltas
  share the same bounded writer. The [kernel](../../../crates/aw-agent-kernel/src/turn.rs)
  can complete without text. [Stock snapshot admission](../../../crates/aw-providers/src/catalog/admission.rs)
  still describes text-output operations. No stock HTTP media generation.
- [PreparedRequest](../../../crates/aw-providers/src/provider/codec.rs)
  supports public text history and functions. Use `ResponseEvidence::Protocol`
  for native decoding or `MeteredTokens` for streamed Chat with usage.
  Attempt staging, send authority and settlement remain with the sender.
- [SDK input](../../docs/SDK.md#submit-ordered-text-and-media-in-rust) and
  private browser attachments have specific lifetimes. Neither is permission
  to persist, replay or publish generated media.

## Small Rust surface

For an explicitly capable in-memory provider, `photo` and `clip` are validated
`PromptMedia` values. `Text`, `Audio` and `Image` are `ContentType` variants:

```rust
pub enum Part<'a> {
    Text(&'a str),
    Media(MediaRef<'a>),
}

let input = [
    Part::media(&photo),
    Part::Text("Describe the change and narrate it."),
    Part::media(&clip),
];
let output = OutputSpec::allow([Text, Audio, Image]).require([Text, Audio])?;
let request = Generate::new(&input).output(output);
let result = agent.generate(request, cancel, observe).await?;
if let Some(answer) = result.answer() {
    for part in answer.parts() {
        // Borrow the accepted final content in logical order.
    }
}
```

- **One borrowed view, different owners.** `Part::media(&PromptMedia)` borrows
  an admitted input. `MediaRef` exposes kind, verified descriptor and bounded
  access to authorised content. Small payloads share immutable bytes; large
  payloads use owner-scoped immutable handles. No public path, URL, credential,
  implicit fetch or base64 in history. Reusing output as input needs current
  read and send authority plus input validation. A digest identifies bytes;
  it does not grant access.
- **Request, not another options universe.** `Generate` borrows the slice and
  carries the output request. Reuse the selected model, existing generation,
  schema, cancellation, hooks and admission paths. Normalise legacy prompt,
  PNG and `TurnOptions.parts` once. No competing input fields or double
  prepend. The common text call remains `agent.prompt(...)`. Both enter the
  same Agent loop. Don't require `aw-tools` or a media allocator in a
  text-only build.
- **Requested vs actual.** Default to text. `allow` is a nonempty set;
  `require` is its subset. Reject an empty allow-set or invalid subset before
  admission. Each required kind must appear at least once in the final
  answer. Always require some accepted content. Neither fixes output order
  or count. Use the existing [ContentType](../../../crates/aw-agent-kernel/src/message.rs)
  vocabulary; binary needs an explicitly supported format.
  Keep concrete constraints (codec, voice, size, duration, count) with the
  selected operation. Do not invent a universal media settings bag.
- **Owned result, borrowed iteration.** The result owns the Turn and admitted
  output. `turn()` exposes outcome and receipts even on a returned failed
  Turn. `answer()` is absent unless completed; its `parts()` yields `Part<'_>`
  without copying payloads. Reuse single-text storage and borrow ranges.
  Allocate a parts table only when needed. No duplicate body
  beside a transcript. A text projection is not authoritative mixed content.
- **Separate control.** Tool proposals, results, finish, refusal, usage and
  private continuation are not MIME kinds. Use exact call/result IDs. Preserve
  relative positions where a protocol interleaves calls and content; reject
  lossy replay. A tool round need not meet final answer requirements. Don't
  count progress, attachment labels, a refusal or private reasoning as a
  final answer. A requested caption is ordinary text. A tool result can
  carry the same ordered content where qualified; retain its role, source,
  call ID and disclosure limits. Never put an encoded file in `ToolOutput::text`.
  Structured JSON constrains a defined text payload, not every media part.
  Reject ambiguous schema/media combinations until explicitly supported.

For example, a reply `text → image → text → audio` satisfies the request
above. `text → image` does not. An image-only request can instead use
`OutputSpec::allow([Image])`; the image must not depend on a synthetic
caption to complete the Turn. A video with a sound track is one video
part, not a separate requested audio part.

## Admit the actual operation

1. Resolve one operation, executor, exact model and protocol/dialect. Intersect
   installed encoder **and** decoder, local policy, grants, selected snapshot
   and request. Check required inputs, requested outputs, ordering, combinations,
   format, transport and resource limits. A list containing image and audio
   separately does not prove simultaneous support. No text prerequisite when
   the operation needs none.
2. Reuse `ModelContract`, `ModelFacts` and catalog input/output facets. Keep
   required, supported, unavailable and unknown distinct. Encode only a
   qualified combination. Unknown discovery is not permission or a new
   universal ban on existing manually configured routes. Preserve an explicit
   negative. Refuse unsupported requests before dispatch; never silently
   caption, drop, reorder, transcode, fetch or reroute.
3. Use [one provider invocation](#one-provider-invocation) for all finite
   generation. Check the caller, journal and output destination can retain
   the requested result before the first send. Text-only paths cannot opt
   into a lossy downgrade.
4. At terminal success validate actual parts against the request and limits.
   A permitted nonempty image alone can complete; a missing required audio part
   cannot. A text-only caller must not silently lose unexpected media. Factor
   the portable terminal transition around complete, accepted content. Keep
   `complete_text` and existing text traces compatible. Do not fabricate text,
   label media as `TextCompleted` or let an inert Actor type tag grant media
   access. Keep decoders and custody out of the kernel.

## One provider invocation

Migrate the [Provider trait](../../../crates/aw-agent-core/src/provider.rs)
with the [Agent migration](../shared-agent-apis/README.md#agent-entry).
Replace `stream`, `stream_tools`, `invoke`, `invoke_with_options` and
`invoke_admitted` with **one required execution method**. Stock adapters share
[one HTTP executor](../../../crates/aw-providers/src/provider/mod.rs);
a delegated adapter should not need a dummy stream implementation.

```rust
// dyn Provider. Defaults shown below in prose; independent operations omitted.
fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport>;

fn invoke<'a>(
    &'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>,
) -> ModelFuture<'a>;

fn retry_projection(
    &self, kind: RetryKind, request: &ModelRequest<'_>,
) -> Option<[u8; 32]>;
```

1. **Capability, without disclosure.** Replace `validate_turn_options`,
   `validate_model_options`, `validate_model_request`, `supports_tools` and
   `request_tool_limit` at this boundary with `preflight`. Give it the exact
   model, operation, content descriptors, output contract and bound controls,
   not prompts, media bytes, history or the Actor's declarations. Use the
   existing resolver and `AdmittedRequest`. Return effective `ModelFacts`
   where known and `ToolInputLimit`, retaining continuation requirements.
   Default: ordinary text only, no tools or options. No I/O, credential
   lookup, new grant or capability inferred from the presence of a method.
   Keep recorded facts, compaction and delegated identity independent.
2. **One request.** Core checks the result against the actual input and
   frozen offer. `ModelRequest` borrows messages with parts attached to their
   originating message, ordered declarations and the resolved intent.
   Tool follow-ups do not reattach input to the newest message. Check exact
   combinations and continuations before disclosure. Reuse this same view
   for wire size, encoding and comparison. No second model parameter next to
   the identity. Never include the Agent, credentials or a journal in it.
3. **Authority stays separate.** `ModelCall` lends that request with exactly
   one access path. No freely settable flags or independently optional context
   and admission. Checked constructors enforce model and scope consistency;
   only Core can create an admitted call. Forward the whole call on wrappers.
   Do not infer, upgrade or downgrade access:

   | Access | Example | Rule |
   | --- | --- | --- |
   | Direct | `Conversation`, local worker after its own grant | No Agent authority or synthetic identity |
   | Bound | Summaries, routing, auxiliary work | `InvocationContext` identifies work; it cannot unlock private state |
   | Admitted | Original Agent dispatch | Borrow `AdmittedInvocation`; revalidate after waits and immediately before each send |

   [SecretStore and OAuth](../../../src/lib.rs), lazy loading and other
   wrappers must preserve the recheck across credential and transport setup.
   [Delegated inference](../../../crates/aw-inference/src/owner.rs) requires
   its exact binding and refuses a direct call. Its worker still verifies its
   own grant and receipt. A call is neither serializable nor clonable.
4. **One writer.** Keep the existing `Send` future at the dynamic boundary.
   `ModelOutput` is a concrete bounded writer borrowed for that call, not a
   new async trait or a broadcast stream. Text providers use `out.text(s)?`
   and return `ModelReply::answer(usage)`. Consecutive `text` writes extend
   a single part. Use explicit boundaries for adjacent distinct text parts.
   Rich and buffered replies use the same assembler and part operations. A failed
   write poisons acceptance even if an adapter ignores the error. Reborrow
   the writer across an await; do not borrow it for its entire storage lifetime.
5. **Optional comparison.** Replace both projection methods. Default `None`.
   Keep opening and tool-round eligibility and identities distinct even with
   an empty offer. No I/O, retention or implicit retry. A structurally valid
   history can contain a now-hidden tool. If [exact comparison](../../../crates/aw-agent-core/src/agent/tool_checkpoint.rs)
   cannot prove that history and the current offer, withhold the proof. Never
   re-offer a tool to make a retry possible. Keep private, media and other
   unqualified requests excluded.

## One terminal decision

```rust
pub enum Finish {
    Answer,
    Calls(CallBatch),
    Refused,
    Incomplete,
}
```

- `ModelReply` carries one `Finish`, usage and a separately protected
  continuation. No second body, free-form finish plus independent call vector,
  or default successful reply. `CallBatch::try_from(calls)?` checks nonempty
  count, envelope and original ID uniqueness, then owns the existing vector.
  Lend `batch.as_slice()` to policy and inspection without cloning arguments.
  Reuse the kernel checks; Turn-wide duplicate and budget checks still belong
  to TurnMachine. A well-formed batch grants no execution.
- Translate each native finish **once** in the selected codec. A dialect
  permitting stop with calls produces `Calls`, never `Answer`. Reject
  contradictory or unrecognised terminals. No string branching in Agent,
  schema validation, routing, summaries or auxiliary work. Answer-only paths
  reject calls. Keep `CompletionMeta` and existing reason strings as historical
  and display projections, not another decision maker.
- A model finish is a candidate, not `Outcome::Completed`. Seal **this
  round's** content, verify requested output and schema, then apply the
  [whole-proposal check](../shared-agent-apis/README.md#round-restrictions)
  before success. Discard earlier progress from this check, not from factual
  records. A refusal or incomplete reply has no accepted final parts. Keep
  payment evidence independent of acceptance, attachment and notification.
- A metered, unusable proposal is a decoder result **without** executable
  calls, not a fifth way to complete a Turn. A sender that can correct it
  stages that attempt privately; discard its provisional output, settle its
  usage and start a fresh bounded attempt. Never leak rejected text or calls
  to the next attempt, history or a preview. No correction after publication.

## One decoder per response

[Response API](RESPONSES.md) separates Core response requirements,
private capture and the selected wire proof. The prepared path below remains
available when AW owns encoding.

Separate the transport from the existing [decoder dispatch](../../../crates/aw-providers/src/provider/stream.rs).
The stock client and a restricted sender drive the same per-protocol state.
The public seam for an external sender is a bounded byte consumer, not the
internal protocol enum. A prepared request here is a credential-free codec
projection, not a dispatch grant or a new durable object. `out` is the
attempt's bounded output writer. Borrow it for the decoder's lifetime.
Return only terminal evidence or a non-executable rejection from `finish`.

```rust
// In the caller's attempt scope, after checking the HTTP envelope.
let mut decoder = prepared.decoder(&mut observation, out)?;
while let Some(chunk) = body.next_chunk().await? {
    decoder.push(&chunk)?;
}
let response = decoder.finish()?; // only on clean transport EOF
```

- Reuse `Lines::push_each`, `Sse`, NDJSON, native assemblers and
  `Observation`. Interpret completion per protocol: Chat's marker is not a
  Gemini finish or an Ollama terminal record. No Chat framing imposed on
  binary responses. Validate before extending buffers. A fatal error poisons
  the response; no executable calls or success on drop. A text codec
  cannot silently drop native media and accept the remaining caption
  or calls. Check individual parts and terminal aggregates. A private
  thought is not a Tool proposal.
- Enforce structural integrity for every codec. Bind additional evidence to the
  request, not `strict: bool`. Refuse before sending if the codec cannot supply
  required evidence. Do not require a Chat token total for an operation priced
  per image or second. Never infer missing usage or fabricate a finish.
- **Metered Chat case:** require exact model, consistent response ID, one
  choice, explicit compatible finish, refusal checks, function evidence,
  ordered contiguous call indices, original unique IDs, one consistent
  terminal usage report with checked sum and detail bounds, one marker and
  clean EOF without trailing data. Check original events and joined argument
  bytes using the [shared object parser](../shared-agent-apis/README.md#validation).
  A proven unusable proposal can return a bounded count and fault *without
  calls*. Ambiguous framing, indices or metering cannot. Never infer repair
  authority from an error. HTTP status, native trust, destination and retry
  policy stay with the sender.
- Preserve earlier observations if later bytes in the same chunk fail.
  Keep per-send `Attempt`, `Meter` and caller-owned `Observation` outside reply
  acceptance. Expose the existing `reported_total` by read-only accessor;
  it is evidence, not a settlement. Distinguish estimated, reported, unknown
  and conflicting usage. Retain charges on rejection, cancellation and failed
  attachment. Do not double count inclusive token details.

## Stream without changing the result

The ordinary writer accepts UTF-8 deltas, explicit text boundaries and
complete validated media in logical order. The [indexed writer](../../docs/SDK.md#decode-interleaved-output-in-a-rust-provider)
stages known-length interleaved parts within the same in-memory answer budget.
A sealed set is not an answer without the provider terminal. The stock HTTP
decoder handles byte fragmentation, not partial media. The following constraints
apply before qualifying binary codecs, spooling or live sources.

- For finite input, borrow validated bytes or read a pinned, authorised
  source in bounded chunks. Encode incrementally where supported, without a
  second whole base64 body. Check both source and encoded wire limits. Never
  assume an input stream can rewind for a retry. Live capture needs its own
  consent, clocks, flow control, cancellation and close semantics.
- Use one bounded part assembler for streamed and buffered bodies. A codec
  maps native part IDs to logical positions. Start a part with format and
  index, feed borrowed text or byte deltas, then seal it. Track order per
  part independently of interleaving. A delimited text delta borrows
  `&str`; partial UTF-8 and base64 units stay with the decoder. A binary delta
  borrows `&[u8]`, not a new packet per chunk. Reject gaps, conflicting
  starts, deltas after seal and duplicate ends. Preserve boundaries; never
  sort by arrival time or treat packet order as audio/video timing.
- Keep raw chunks internal by default. Expose only permitted provisional
  previews to an opted-in sink. Keep existing `AgentEvent` lifecycle events
  separate from media bytes. A preview is never an accepted `Part`. No
  playback, disclosure, execution or durable success merely because a chunk
  arrived. Check signatures, declared MIME,
  actual tracks, lengths and applicable decode limits before release. Require
  complete parts and a valid terminal envelope. Enforce backpressure, part
  count, in-flight bytes, total bytes, decoded dimensions/duration and deadline.
  Spool large bodies only to authorised bounded storage. Clean incomplete
  staging on failure, preserving receipts and paid results for reconciliation.
- A finite response with mixed content is one generation. A long-running
  render with submit/poll/cancel, a live duplex session or a separately billed
  upload has a different lifecycle. Reuse parts, grants and receipts; give
  distinct operations only their actual lifecycle. Don't model polling as
  repeated prompts or a remote URL as content already in custody.

## Delivery boundary

Start with in-memory finite generation and loopback codecs. Keep text,
ordered prompt and structured answer behaviour through the Rust migration.
A journal, device, client or export that cannot preserve the result must refuse
before dispatch, not drop parts afterward. No implicit upgrade of
SQLite, JSONL, delegated inference, Actor payloads or client protocols.
Qualify exact ownership, cancellation, retention, redaction, erasure, restore,
retry and settlement separately before enabling those paths.
