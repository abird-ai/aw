# Finite model responses

[Ordered model I/O](MULTIMODAL.md) · [Work and checks](TODO.md#remaining-work) · [Agent and Tool boundary](../shared-agent-apis/README.md)

**Implemented Rust SDK; adoption is separate.** [Core response types](../../../crates/aw-agent-core/src/generation/response.rs)
and [codec bindings](../../../crates/aw-providers/src/provider/codec.rs) build on
[request views](../../../crates/aw-agent-core/src/provider/call.rs),
[writer](../../../crates/aw-agent-core/src/generation.rs) and
[terminal](../../../crates/aw-agent-core/src/provider/reply.rs).
Signatures omit ordinary imports and private fields.

## Model the operation, not the wire

A **request** can have ordered text, images, audio and video as input. A
**response** is bounded content plus one terminal candidate. An answer can
have no text. A proposal can carry incidental text without being an answer.
A **Turn** can use many responses. Only the Agent accepts a Turn.

| Question | Owner | Shape |
| --- | --- | --- |
| Can this exact combination run here? | Core and selected provider | Existing `ModelIntent` → `RequestSupport`, model facts and destination checks |
| What may come back from this request? | Core | `ResponseSpec` borrowing the model, output contract, offer and known IDs |
| How is it represented and proved? | Codec | Protocol-specific binding → single-use `ResponsePlan`; no encoding required |
| Where do parts go? | Core | Existing `ModelOutput` or a private stage using the same writer |
| What ended this response? | Core | `Result<ModelResponse>`; only the reply arm contains a `ModelReply` |
| What work was observed? | Sender | Separate per-send `Observation` and receipt, including on failure |
| Can we disclose, execute, correct or finish? | Current owner | Existing admission, journal, `RoundPolicy`, `ToolPolicy`, `TurnMachine` and `Generation` |

No `ChatContract`, `ChatOutcome`, universal event enum or new provider trait.
Keep `aw_providers::config::ModelContract` for **resolved encoder capabilities**.
An operation's requirements are neither capabilities nor access. Keep
`Provider::invoke(call, out) -> ModelFuture` returning `Result<ModelReply>`.
Most providers and Agent callers need no new types.

## Core projection

```rust
// aw_agent_core::response; no HTTP, catalog, SSE, credentials or journal.
impl<'a> ModelRequest<'a> {
    pub fn response_spec(&self) -> Result<ResponseSpec<'a>>;
}

impl<'a> ResponseSpec<'a> {
    pub fn new(model: &'a str, output: OutputSpec) -> Result<Self>;
    // With structured-output. Borrow the already compiled validator.
    pub fn with_schema(self, schema: &'a OutputSchema) -> Result<Self>;
    pub fn with_calls(
        self,
        offered: impl IntoIterator<Item = &'a str>,
        prior_ids: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self>;
    pub fn limit_calls(self, limits: CallLimits) -> Result<Self>;
    pub fn limit_output(self, bytes: usize) -> Result<Self>;

    pub fn model(&self) -> &'a str;
    pub fn output(&self) -> OutputSpec;
    pub fn output_bytes(&self) -> usize;
    pub fn has_call_history(&self) -> bool;
    pub fn schema(&self) -> Option<&'a OutputSchema>; // structured-output
    pub fn calls(&self) -> Option<&CallSpec<'a>>;
    pub fn stage(&self) -> ResponseStage<'_>;
}

pub struct CallLimits {
    pub max_calls: usize,
    pub max_argument_bytes: usize, // compact JSON per member
}

impl CallSpec<'_> {
    pub fn limits(&self) -> CallLimits;
    pub fn offers(&self, name: &str) -> bool;
    pub fn used(&self, id: &str) -> bool;
    pub fn check(&self, batch: &CallBatch) -> Result<()>;
}
```

- Derive the spec **after** the round offer is frozen. Use the actual model,
  output, schema, declarations and original prior call IDs in that request.
  With caller-owned encoding, build it from the same validated inputs as
  the bytes. No prompts, message bodies, credentials, raw arguments or
  private continuation reach the spec. AW cannot attest equality to bytes it
  never saw. The sender must pin both to the same immutable request.
- No calls by default. Bind once; an empty current offer remains answer-only
  even with Tool history. Reject duplicate names, malformed tokens and
  inconsistent history. Compare IDs exactly; never trim, manufacture or
  translate. Reuse kernel token rules and existing request bounds. Borrow
  names and IDs, not whole messages; collect bounded references only where
  needed. No allocation for the common text/no-offer projection. No dummy
  Tool registrations or fake user message to use a decoder.
- A projection from `ModelRequest` is already bound, including an empty
  offer; no replacing the schema or adding calls. `limit_calls` sets a
  ceiling even on an empty offer; it never enables calls. Limits only narrow;
  reject contradictory requests before I/O. Existing ceilings: 32 parts
  sharing 512 KiB, 128 calls, 64 KiB compact object per call. The writer's
  remaining allowance can be smaller. Keep token, transfer, decoded-content
  and application encoding budgets distinct.
- `CallSpec::check` is for already assembled calls. Share the same predicates
  with assembly, not a second JSON parse or a second Tool policy. A `Value`
  cannot prove raw length, unique source keys or original spelling. The codec
  checks those at ingress. The Agent still checks IDs omitted from history,
  the Turn budget, declaration revisions, arguments, grants and effects.
- `ModelIntent::inputs()` stays the descriptor-only preflight. Account actual
  input modalities separately; a decoder with no such evidence must not report
  zero images merely because it did not encode the request.

## One terminal vocabulary

```rust
// aw_agent_core::response
pub enum ModelResponse<R = ModelReply> {
    Reply(R),
    Rejected(RejectedProposal),
}

impl RejectedProposal {
    pub fn new(count: usize, fault: CallFault) -> Result<Self>;
    pub fn call_count(&self) -> usize;
    pub fn fault(&self) -> CallFault;
}

#[non_exhaustive]
pub enum CallFault { InvalidArguments, UnofferedFunction, InvalidId, TooManyCalls }

// Optional, private explanation of a refusal, not answer content.
impl ModelReply {
    pub fn with_refusal_text(self, text: String) -> Result<Self>;
    pub fn refusal_text(&self) -> Option<&str>;
}
```

`R` changes only who holds the content: a borrowed writer leaves `ModelReply`;
private capture returns `CapturedReply`. No protocol or modality type parameter.
Use `Result` for failures, not an `Unknown` reply. Keep these cases disjoint:

- `Reply` has the existing `Finish::Answer`, `Calls(CallBatch)`, `Refused` or
  `Incomplete`, usage and protected continuation. A refusal is not a corrupt
  proposal. Neither `length` nor filtering grants a retry. Only `Calls`
  contains calls. A completed decoder does not imply `Outcome::Completed`.
- A codec may attach nonblank, bounded refusal text **only** to `Refused`,
  once. Keep it out of `Debug`, serialization, `into_parts`, provider replay,
  errors, observations and the transcript. The API does not reconstruct it
  from a receipt. A private adapter needing the explanation reads it before
  projecting the reply. Absence of text alone says nothing about refusal.
- `Rejected` means a **known unusable proposal** under the selected evidence
  contract. Carry only a positive bounded count and a proved fault. No raw
  data, calls, private text, partial group or inferred correction permission.
  Construction checks shape, not provenance. Never accept this by
  deserializing an upstream field.
- `Err` covers missing proof, malformed framing, ambiguous identity, unsupported
  output, cancellation, writer failure and transport loss. A late fault
  defeats a prospective rejection as well as a reply. Do not match strings.
  A decoder cannot attest non-dispatch. Preserve the first writer error.
- An adapter returning to `Provider::invoke` forwards one selected reply
  or an error. It never converts a rejection to `Finish::Refused`, empty
  content or executable calls. Metering and any correction stay outside
  `RoundPolicy`. No changes to serialized `ModelReply`, receipts or Turn state.

## One writer, optional private capture

```rust
impl<'s> ResponseStage<'s> {
    pub fn writer(&mut self) -> &mut ModelOutput<'s>;
    pub fn settle(self, reply: Result<ModelReply>) -> Result<CapturedReply>;
    pub fn finish(self, terminal: Result<ModelResponse>)
        -> Result<ModelResponse<CapturedReply>>;
}
impl CapturedReply {
    pub fn reply(&self) -> &ModelReply;
    pub fn answer(&self) -> Option<Answer<'_>>;
    pub fn into_call_parts(self) -> Result<(ModelReply, String)>;
    pub fn forward(self, out: &mut ModelOutput<'_>) -> Result<ModelReply>;
}
```

- Ordinary providers write directly to the supplied writer. No stage or
  full-body copy on that path. A caller needing atomic visibility, correction
  or direct rich output opts into a private sink. Store its text inside the
  writer instead of a closure borrowing its own container. Reborrow for each
  invocation; no self-reference, shared lock or second assembler.
- `finish` consumes one stage. Use the same writer settlement as
  `ModelOutput::settle` and the Agent, including sticky faults and indexed
  completeness. On rejection, failure or drop release no content. A writer
  fault overrides a purported rejection. A rejection must match a nonempty
  offer and bounds (`TooManyCalls` only above the selected cap, other faults
  only within it). On `Answer`, check nonempty content, required kinds
  and the selected final-text schema against this round alone.
  On `Calls`, check the bound batch; no media in a Tool round. Keep refusal
  and incomplete terminals without an answer. `answer()` lends the existing
  ordered `Answer::parts()` view; it is not a completed Turn.
- `forward` is optional and consuming. Transfer only the selected answer's
  parts in order, preserving text boundaries and moving validated media;
  forward ordinary calls without incidental progress, refusals and incomplete
  replies without content. A private Tool continuation can bind original
  assistant text. Keep that pair via `into_call_parts`; `forward` refuses to
  separate it. Recheck destination limits. A sink can fail after
  partial delivery: stop, never correct or retry on that basis. No promise
  of transactional publication to an arbitrary callback.
- No capture is required for in-process multimodal generation today:

```rust
let parts = [Part::media(&clip), Part::Text("Describe this clip.")];
let output = OutputSpec::allow([ContentType::Audio, ContentType::Text])
    .require([ContentType::Audio])?;
let request = Generate::new(&parts).using(&selected).output(output);
let generation = agent.generate(request, cancel, observe).await?;
if let Some(answer) = generation.answer() {
    for part in answer.parts() { consume(part)?; }
}
```

A capable provider may use `out.media(...)`, `out.text(...)` and
`out.text_boundary()` or `out.indexed(count)?` for known-length interleaving.
Part indexes are **not** Tool-call indexes. Validate formats and lengths
before allocation. Require all slots sealed in logical order. Image-only
works without a caption; a text-only codec must refuse this audio request.
Keep feature gates, schema combinations, in-memory custody and no implicit
fetch. This API does not add HTTP media codecs, persistent media,
unknown-length spooling, realtime duplex or long-running jobs.

The staged path also works **without a codec**. For example, a trusted
caller with a preflighted, multimodal `ModelCall` can keep a result private
until it validates. The spec borrows the request's underlying data, not the
`ModelCall` handle. Moving the call still transfers exactly one admission.

```rust
let spec = call.request().response_spec()?;
let mut stage = spec.stage();
let result = provider.invoke(call, stage.writer()).await;
if let Ok(reply) = &result { observe_usage(reply.usage()); }
let captured = stage.settle(result)?;
if let Some(answer) = captured.answer() {
    for part in answer.parts() { consume(part)?; }
}
```

`settle` is the reply-only form for `Provider::invoke`; `finish` maps the
same settlement over a decoder's reply or discards a rejected stage. Do not
settle twice. The caller still handles non-answer terminals explicitly.

## Codec binding without a second encoder

Bind a **concrete wire reader** to the response spec before sending. The
reader knows how to prove its native terminal, including which optional
evidence it can provide. Do not make Agent Core know whether there is a
stream, an HTTP connection, a token report or even JSON.

```rust
// aw_providers::codec; named wire options only at this boundary.
impl chat::Completions {
    pub fn metered(tokens: TokenLimits) -> Self;
    pub fn usage_aliases(self, aliases: chat::Aliases) -> Self;
    pub fn validate_usage(self, accept: fn(chat::UsageReport<'_>) -> bool) -> Self;
    pub fn indexed_calls(self) -> Self;
    pub fn json_limits(self, limits: JsonLimits) -> Self;
    pub fn filtered_refusal(self, max_chars: usize) -> Self;
    pub fn forbid_field(self, key: &'static str) -> Self;
    pub fn bind<'s>(self, spec: &'s ResponseSpec<'_>) -> Result<ResponsePlan<'s>>;
}

pub struct TokenLimits { pub input: u64, pub output: u64 }
pub struct JsonLimits { pub raw_argument_bytes: usize, pub depth: usize }

impl<'s> ResponsePlan<'s> {
    pub fn native(profile: &Profile, spec: &'s ResponseSpec<'_>) -> Result<Self>;
    pub fn decoder<'io, 'out>(
        self, observed: &'io mut Observation, out: &'io mut ModelOutput<'out>,
    ) -> Result<ResponseDecoder<'io, 'out>> where 's: 'io;
}
impl ResponseDecoder<'_, '_> {
    // Existing push(&mut self, chunk: &[u8]) -> Result<()>.
    pub fn finish_model(self) -> Result<ModelResponse>;
}
```

- For a resolved profile, use `let spec = call.request().response_spec()?;`
  then `ResponsePlan::native(profile, &spec)?`. This selects the native reader
  without creating a body. It does not promise exact metering. Use a specific
  proof binding instead when more is required. A reader needing additional
  private request facts must refuse, not guess them from a profile.
- `bind` validates settings, codec support for the *combination* (including
  schema, tools, continuation and evidence) and local ceilings. No `strict`
  flag. The metered reader checks wire evidence; stage settlement validates
  any compiled final schema. No destination, profile, request JSON, provider, client or secret
  required for this reader. Unsupported proof is an error, never a fallback.
  A media reader would bind its own format and evidence to the same spec,
  not implement dummy token accounting or accept Chat options.
- `ResponsePlan` is single-use; keep the protocol dispatch enum private.
  No trait per wire format. Reuse the native [stream](../../../crates/aw-providers/src/provider/stream.rs),
  [assembly](../../../crates/aw-providers/src/provider/decode.rs) and
  [metering](../../../crates/aw-providers/src/metering/observation.rs).
  Require a fresh observation and healthy writer. Enforce the narrower
  spec/writer bounds during writes, not just after collecting content.
- Preserve [PreparedRequest](../../../crates/aw-providers/src/provider/codec.rs)
  for AW-owned public-text encoding. Its existing `decoder` and stock HTTP
  drive the same machinery, retaining native vs metered semantics, including
  ordered slots by default. `finish_model` is the common terminal; old
  `finish()` projects to `DecodedResponse` and `ProposalFault` without
  changing exhaustive matches. Refuse unrepresentable new faults on that
  legacy path, never relabel them. No second parser or second finish.
- A composable core does not require every adapter to use AW codecs. An
  in-process generator writes validated media directly. A custom codec can
  use `CallSpec`, `CallBatch`, the writer and the same terminal checks without
  depending on `aw-providers`. Re-export the needed response types for
  codec-only consumers.

### Restricted sender example

The sender already validated the request and retains its bytes. The following
case needs an exact ID, terminal tokens, interleaving, original argument
limits and a bounded filtered refusal. Only this adapter knows those rules.

```rust
let spec = ResponseSpec::new(&expected.model, OutputSpec::default())?
    .with_calls(expected.names.iter().map(String::as_str),
                expected.call_ids.iter().map(String::as_str))?
    .limit_calls(CallLimits { max_calls: 4, max_argument_bytes: 16 * 1024 })?;
let plan = chat::Completions::metered(TokenLimits {
        input: u64::from(input_ceiling), output: expected.max,
    })
    .usage_aliases(chat::Aliases::Ignore)
    .validate_usage(|u| u.cached_input().valid_if_present() && u.reasoning().valid_if_present())
    .indexed_calls()
    .json_limits(JsonLimits { raw_argument_bytes: 16 * 1024, depth: 32 })
    .filtered_refusal(2048)
    .forbid_field("rejected_tools")
    .bind(&spec)?;

let mut stage = spec.stage();
let mut observed = Observation::default();
// Host operations below stand for the one authorized send and its receipt.
let terminal = async {
    let mut body = sender.send_checked(&request_bytes).await?;
    let mut decoder = plan.decoder(&mut observed, stage.writer())?;
    while let Some(chunk) = body.next_chunk().await? {
        decoder.push(&chunk)?;
    }
    decoder.finish_model() // only after clean EOF
}.await;
let response = stage.finish(terminal);
record_send(&observed, &response)?; // also on Err; reconcile uncertain commit
match response? {
    ModelResponse::Reply(reply) => normalize(reply, &observed),
    ModelResponse::Rejected(fault) => classify(fault, &observed),
}
```

Here `record_send` records facts, not an invoice. The sender owns cancellation
and abandonment even when the future is dropped before this line. A stopped
caller, partial response or lost receipt is not proof the upstream stopped.

### Evidence for this binding

- Keep `ResponseEvidence::Protocol` native. `MeteredTokens` requires the
  exact model, one stable nonblank response ID (1–256 bytes, no whitespace
  or controls), one choice at index zero, explicit compatible finish and
  verified totals. `indexed_calls` opts into an unambiguous fragment grammar,
  not a relaxation of any other proof. Allow only comments, blank lines and
  `data:` in this SSE mode. Never synthesize EOF, a finish or `[DONE]`.
- Parse each event once with the [bounded object parser](../../../crates/aw-agent-core/src/json.rs).
  Reject duplicate decoded keys, invalid role, choice, delta, type, misplaced
  fields, malformed reasoning, legacy calls, errors and unsupported parts.
  Each `forbid_field` adds an exclusion at the envelope, choice and delta,
  even for null. Distinguish omitted Tool fragments from null or malformed
  fragments. Never log or return private reasoning.
- Check observed usage before rejecting another field in a parsed event.
  Require a single report at finish or on the sole subsequent `choices: []`
  event. Earlier absent/null usage is not zero. Require unsigned counts,
  checked positive sum equal to total and valid cache/reasoning subsets.
  Expose `Observation::token_overrun(&self) -> bool` (sticky for either
  ceiling, including a known excess in an otherwise invalid report).
  Keep prior usage, invalid/conflict flags and known overruns on error,
  cancellation and drop. A known excess outranks a later failure. No
  extrapolating prices or exact usage from a partial report.
- `UsageReport` exposes checked `input_tokens`, `output_tokens`,
  `total_tokens` and borrowed `breakdown`. `cached_input()` and `reasoning()`
  preserve canonical detail shape as `Detail::{Absent, Null, Incomplete, Value}`.
  Top-level prompt cache hits/misses are recognized by default, ignored or
  forbidden by policy. Never use them to fill a missing nested field.
  The optional predicate runs at most once after mandatory usage checks.
  False marks `invalid_usage` and prevents both replies and typed rejections.
  No raw event access, mutation, settlement or callback on each delta.
- `stop` needs visible nonempty text. `length` has no calls. In filtered
  mode only `content_filter` may have refusal text: nonblank, bounded in
  Unicode scalar values across fragments, empty content, no calls. Expose
  `reply.refusal_text()` only on the verified refusal after clean EOF.
  Normalize once to `Finish`; the binding proves which native reasons are
  legal, not a reverse lookup from a generic finish.
- Require exactly one complete marker. Reject trailing `data:` immediately
  (even without an event separator), bare `data`, pending SSE data and
  unfinished lines. The sender verifies HTTP status, media type and clean
  transport EOF. Drop or a fatal `push` permanently prevents terminal release.
- Expose existing `framing::Lines::push_each` and `Sse::has_pending_data`
  for lower-level users. Deliver lines as completed, including CRLF split at
  arbitrary bytes. Count all wire bytes including comments. Process the
  allowed prefix **before** rejecting an oversized chunk. Keep 32 MiB wire
  and 1 MiB line/event caps. A valid early overrun must survive a later
  bad line in the same chunk. No caller splitting, collecting or reparsing.

### Indexed calls and rejection

1. Check `index < 128` before shifting or indexing. Append split ID, name
   and argument strings in arrival order per zero-based slot (`0,1,0` is
   legal). Track seen and explicitly function-typed positions; reject wrong
   types or shapes. At finish require identical, nonempty masks contiguous
   from zero. A slot number is not a call ID. Emit in position order.
2. Keep executable state only within the selected cap. An out-of-cap slot,
   even the first, switches to evidence-only collection **before** indexing.
   Drop executable payloads on a proven member fault too. Continue structural,
   identity, type, finish and usage checks. No ignored decoder error,
   truncated JSON, pretend empty object or partially executable prefix.
3. For admissible positions validate original tokens (1–128 ASCII bytes
   from letters, digits, underscore, dot, colon and hyphen), distinct IDs
   including supplied history, exact offer and object arguments. Bound the
   joined string before parsing, apply the selected depth to events and
   argument JSON, count compact bytes separately. Reuse the parsed value
   and compact-size check. No `Value` round trip to prove original bytes.
4. Release a fault only with an actual offer, explicit `tool_calls` finish,
   structurally complete group, valid incidental content, no refusal and
   all required terminal evidence through EOF. Count the **final** set,
   not the highest index. Excess cardinality is independently provable;
   otherwise require a definite member fault. Never infer one from sparse
   indices, missing type, parsing the outer envelope or a generic failure.
   A bad ID byte or overflow, duplicate complete ID or known reuse proves
   `InvalidId`; a missing fragment without proof does not. A syntactically
   valid name outside the offer proves `UnofferedFunction`. Broken joined
   JSON, non-object or a proved argument limit gives `InvalidArguments`.
   Use a fixed priority among proved faults (excess count, ID, offer,
   arguments), never fragment arrival order. Keep checking IDs and names
   within the local cap after discarding argument payloads. Failure of any
   independent evidence check always wins.
5. The example's **caller** maps contiguous 5–128 to `too_many` and proven
   faults in groups of 2–4 to `invalid_id`, `unknown_tool` or `invalid_member`.
   Singletons keep ordinary errors. Never embed this repair table in Core.
   The model service emits one bounded private result. The gateway rechecks
   mode, shape, counts, identity, usage and its own encoded cap before
   settlement. Only the controller may decide to correct or authorize work.

## Physical sends and logical attempts

A round can have multiple invocations; one invocation can hide multiple
physical sends. A paid rejection, an accepted correction with two calls, then
an answer means **two rounds, two invocations, three sends, two calls** in
the absence of other retries. Keep `InvocationContext::ordinal` logical.
`AttemptId` is process-local, never a durable idempotency key.

```rust
// Sticky, negative-only evidence on the original invocation writer.
impl ModelOutput<'_> {
    pub fn note_possible_dispatch(&mut self);
}

// In a managed adapter, at each irreversible handoff:
call.revalidate()?;
owner.check_and_reserve_send(&intent)?;
out.note_possible_dispatch(); // original writer, not the disposable stage
let receipt = sender.send_once(&intent).await;
```

- No positive `mark_not_sent`, reset or automatic retry API. Before the
  first possible handoff a trusted refusal can still be `BeforeDispatch`.
  Once marked, even with zero visible output, the common writer settlement
  rejects that classification for the whole invocation. Preserve the
  original error when it is already non-retryable. Recheck grants, funding,
  deadline and Stop after waits and immediately at the send boundary.
- This opt-in is for adapters with hidden sends. Preserve the stock single-send
  transport's positive no-start checks. The writer cannot detect undisclosed
  work by a noncooperating provider.
- The marker is conservative, not a receipt, durable proof or permission.
  Hide no dispatch from it. Each send needs its own owner-side identity,
  exact request, admission, reservation, observation and settlement, including
  corrections and confirmed rate limits. A pre-send failure on correction
  cannot erase the first charge. On abandonment consult the original owner,
  never recover from a writer flag. No transparent resend on failure.
- Discard rejected stages before correction. Report the selected reply's
  usage on the existing invocation path; never add it twice to the sender's
  ledger. A normalizer with no Agent needs no logical writer. A controller
  with a normalized response needs no SSE codec. Keep wire IDs, offers and
  accepted receipts correlated across the trust boundary.

## Dependency and adoption boundary

- `http` is default-on in `aw-providers`. `default-features = false`
  retains codecs, framing and observations without `reqwest` or its TLS
  features. Gate clients, discovery I/O, credential flows and HTTP-only
  helpers with their dependencies. Replace `reqwest::Url` in shared config
  with the underlying `url::Url`; separate body decoding from the HTTP
  stream pump. Keep media features orthogonal. Inspect
  the real consumer's resolved feature union and trust roots, not just a
  reduced crate build. Avoid changing dependency ranges without a measured
  resolver conflict and locked consumer verification.
- Local coverage: private capture, no-caption media, sticky dispatch,
  interleaving, invalid suffixes after usage and missing terminals.
- Still compare the restricted sender against its actual protocol fixtures:
  original request bytes except intended stream controls, no second send,
  verified rejection vs ambiguous failure, usage and overrun independent
  of chunk splits, native trust and deadline intact. Keep legacy buffered
  routes unchanged. No new provider qualification, billing, ownership
  transfer or rollout follows from this design.
