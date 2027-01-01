# Provider contracts — work and verification

Base: `760a1aaa13643b81f9246aa9aed2eafb80697d2a`

[Design and API decisions](README.md) · [Usage](../../../crates/aw-providers/README.md#resolve-model-capabilities-and-rates) · [SDK](../../docs/SDK.md#choose-an-http-adapter)

## Committed

- `1ca490df`, `e49d5f2d`, `760a1aaa`: shared streaming adapters, presets and
  named connections. Existing bounded discovery, private cache and simple
  USD/MTok estimates. Not full model negotiation or billing.

- `6e7348ee` through `03460d12`: model admission, compaction, scoped HTTP
  contracts, Session controls and provider Settings.

- `1185d1f6`: coordinated Provider and Agent migration. See the
  [host port](../../docs/SDK.md#port-a-rust-host).

## Scope

- [x] Local HTTP resolution: build/route ceilings, connection and exact
  model declarations. Reuse `ModelFacts` and the existing media check.
  `ProviderSelection::supports_tools()` now returns `Result<bool>`; check
  the actual model and current grant. Check device requests before local
  reservation. HTTP wrappers check active thinking and tool history before
  credential lookup. No global catalog read during dispatch.
- [x] Select OpenRouter model discovery by preset adapter. Recognize
  object-shaped reasoning metadata. Project local constraints at read time.
  Local declarations do not grant a model or rewrite discovery observations.
- [x] Named price overrides above the original shared endpoint and
  credential layer. CLI defaults to connection scope. No implicit copying,
  no new invoice or storage schema. Overrides remain estimates.
- [x] **Typed recipes.** Separate codec, portable dialect and endpoint
  policy. `resolve_model` selects connection or exact-model native controls,
  request limits and local ceilings. DeepSeek thinking, OpenRouter Chat
  reasoning and Responses verbosity. Bind private tool replay to the
  public prefix and selected contract. No reconstruction across Turns:
  missing required DeepSeek context stops the request.
- [x] **Model and endpoint views.** Keep observed, local and projected
  capabilities separate. OpenRouter modalities, parameters, reasoning,
  unit rates and explicit public single-model endpoint variants. Distinct
  v2 discovery files; v1 price layers unchanged. Offline CLI and SDK
  inspection, local-only Settings on demand. No automatic upstream
  selection, quote guarantee or new grants.
- [x] **Layered model policy.** Organization/user, connection, workspace,
  project and live Session defaults and exact-ID controls. Explicit discovery
  modes, inclusive/exclusive scopes, replacement catalogs, resettable model
  facts and hard limits. Local CLI and SDK use the existing HTTP contract.
- [x] **Managed defaults.** Optional delegated settings, personal workspace
  and project preferences, numeric bounds and explanations. Preserve the
  unconfigured path and check local controls against the same policy.
- [x] **One live Turn.** SDK and full CLI request overrides after Session
  defaults. Preserve writer restrictions and exact model limits. One
  contract for media, visible tools, tool follow-ups and safe pre-dispatch
  retries; no edits to the next Turn. Check Messages manual budgets and
  Gemini 2.5 thinking budgets before dispatch. Check Gemini defaults
  against local and selected snapshot denials, including after a reset.
  No new durable or remote input format.
- [x] **Executor-local metering.** Opt-in HTTP reports, pinned scoped
  rates, disjoint usage, conditional tariffs and independent reported
  charges. Handle lost streams, retries and matching late charges in
  process. Missing image, audio or video token counts prevent a complete
  estimate. Messages input and Gemini output totals retain independent
  cumulative counters across partial frames. Check Chat and Responses
  totals and cache counts. Reconcile Gemini totals and modality details
  at report delivery. Keep Gemini tool work separate and reconcile
  OpenRouter executions against searches. Missing read counts, known
  detail overruns and conflicting Ollama route labels prevent a full
  estimate. Check cached text and audio against their prompt counts.
  Distinguish missing cached-audio detail, possible overlap and
  contradictory counters. CLI estimates use explicit quantities, not
  stored Turns.
- [x] **Remote compaction, native SDK.** Opt-in stateless Responses
  in-band windows and independently journaled standalone requests.
  Text and native tool rounds, accepted Turn confirmation and explicit
  standalone application. Recheck the live journal scope at private
  replay and dispatch. Enforce model tool exclusions on paid window
  application without discarding the result. No durable format change
  or implicit request.
- [x] **Live method selection.** Host-installed menus, scoped grants,
  revision checks, profile defaults and local Session overrides. Full
  context, recent Turns, registered public projectors, JSONL summary and
  supported private methods. No remote RPC or persisted override.
- [x] **[Admitted snapshot](../../docs/SDK.md#require-a-model-snapshot).**
  SDK (`eba81687`) and [full CLI](../../docs/CLI.md#model-policy-and-discovery-scopes)
  (`d2d5ceca`) can require a fresh discovery row for one memory-only Turn.
  Intersect constraints, revalidate the exact local contract, expiry and
  dispatch credential. Check OpenRouter reasoning budgets against known
  output and context ceilings even without an explicit request maximum.
  Check the local context ceiling, including inherited generation maxima,
  even without a snapshot. No cache reads in the Agent loop or changes
  to grants.
- [x] **Device token caps.** Check the exact model's effective cap after
  resets against the [finite grant](../../docs/DEVICE-INFERENCE.md#3-finite-local-consent).
  Bind worker startup to that same grant before opening receipts.
- [x] **Native path preflight.** Use the endpoint's model segment rules
  for Gemini and Azure generation, keeping the exact ID for policy.
  Check local memory-only print requests even without overrides.
  Keep profile selection and Session policy refusals in the same
  pre-Turn JSONL error format as per-request failures.
- [x] **Discovery consistency.** Check all pages before publishing. Keep
  the lower model/provider output limit and intersect tool flags. Reject
  malformed limits and conflicting duplicate observations. Validate
  Gemini method lists, Gemini/Anthropic continuation fields and thinking
  flags, and OpenAI-compatible tool-call flags before replacing the cache.
  Check Gemini generation exclusions against all pages before filtering.
  List only model IDs that fit the native inference path. Reject
  malformed `top_provider`, OpenRouter `architecture` and the parent
  objects of tool and thinking flags.
- [x] **Advertised controls.** With a selected OpenRouter parameter list,
  check effective token, sampling, verbosity and reasoning controls.
  Check the transmitted effort against a supplied list, including
  OpenRouter `"none"` and resolved DeepSeek levels. Do not require
  efforts for native switches or deterministic text. Carry strict-output
  support to Turn preflight without a cache reread.
- [x] **Native strict answers.** Exact per-request codec under managed
  options policy. Standard Chat, OpenRouter Chat and standard Messages
  preserve native controls and tools. Gemini and native Ollama support
  schema requests without tools or tool history. With live generation
  options, check the final projection before starting the Turn and
  recheck tool history before follow-ups. Implicit Responses schemas
  need the same exact-model Options permission as explicit codecs.
  No new durable or delegated option format.
- [x] **Native media follow-ups.** Bind provider-private Messages and
  Gemini tool context to the original attachments even when a Turn
  does not override generation settings.
- [x] **Native Ollama images.** One optional caption then ordered PNG/JPEG
  images. Check projection, MIME, model refusals and existing part limits.
  Bind private follow-ups to the original media; no new durable format,
  automatic discovery, Cloud support or vision claim for a listed ID.
- [x] **OpenRouter prompt media.** Inline Chat and Responses video
  (WebM/MP4) and audio (WAV/MP3), plus Chat Ogg, FLAC, M4A and
  audio-only WebM on a compatible route. Reuse exact-model, grant and
  selected-snapshot checks. No generic API
  expansion, media outputs, private history export or new billing units.
- [x] **Exact-model request coverage.** Compare local resolution,
  snapshot refusal and actual requests in the existing
  [CLI](../../../examples/sdk-client/test_responses_input.py) and
  [HTTP](../../../tests/http_providers.rs) fixtures. No negotiation,
  implicit refresh or cross-Turn private reasoning custody.

## Remaining work

- [ ] **Beyond one executor.** Production owner journal and crash-safe
  private custody need a separately approved protocol. Media, strict
  output, configuration updates and stored chains remain unsupported.
- [ ] **Billing beyond local reports.** Invoice evidence, subscriptions,
  discounts, route-specific guarantees, additional media units and
  cross-restart settlement remain open. Get explicit approval before
  changing durable receipts, protocol or schema.
- [x] **[Ordered input and output](MULTIMODAL.md).** `Generate` borrows
  text/media. The in-memory writer accepts complete validated parts and
  incremental text. Final results borrow immutable payloads and text ranges.
  Images, audio and video need no placeholder text.
- [x] **[Provider migration](MULTIMODAL.md#one-provider-invocation).**
  One required `invoke`, descriptor-only `preflight` and optional
  `retry_projection`. Ported HTTP, lazy and credential wrappers, delegated
  inference, Conversation, auxiliary callers, examples and fixtures with the
  [Agent migration](../shared-agent-apis/README.md#one-breaking-rust-change).
- [x] **[Terminal decision](MULTIMODAL.md#one-terminal-decision).**
  `Finish` and a checked `CallBatch` separate calls from answers. Kernel
  completion uses accepted content. Historical text receipts remain readable.
- [x] **Finite operation admission.** Reject unsupported outputs, combinations
  and destinations before dispatch. Preserve model input restrictions and
  text codecs. Only explicitly capable in-memory providers may return media.
- [x] **Transport-independent decoding.** A credential-free `PreparedRequest`
  supports public text history and function declarations. The sender owns
  HTTP checks, attempt isolation and settlement. Shared native decoders
  accept whole or fragmented input. Metered Chat requires exact identity,
  terminal evidence and clean EOF; rejected proposals expose no calls.
- [x] **Finite indexed assembly.** [Known-length media and text](../../docs/SDK.md#decode-interleaved-output-in-a-rust-provider)
  share one attempt budget. Validate each payload once and commit in logical
  order only after an answer terminal. Both writers reject non-dispatch
  claims after output. A failed decoder cannot resume at a later terminal.
- [x] **Reject unexpected native payloads.** Gemini mixed payloads,
  partial or thought-marked calls, Ollama image results and Responses media events,
  parts and aggregates cannot silently become text or Tool replies.
  Keep observed usage separate from acceptance.
- [x] **[Finite responses](RESPONSES.md).** Core projection, private staging,
  physical-send evidence, independent codec binding, typed indexed-call
  faults and default-on HTTP feature isolation. No provider trait change.
- [x] **Metered Chat usage.** Select cache aliases before normalization and
  validate original detail presence without a second event parse. Consumer
  vetoes withhold replies and typed rejections, not overrun evidence.
- [ ] **Restricted sender.** Verify the actual consumer feature union, request
  bytes, routing, deadlines, dispatch and settlement against its owner fixtures.
- [ ] **Extended operations.** Qualify concrete mixed-output codecs, custody,
  accounting, decode limits and large-body streaming together. No implicit
  approval for durable, remote, paid, long-running or duplex operations.
  Stock HTTP output remains text and tool calls.

## Tests and verification

- [x] Finite response SDK and usage validation, A1: 149 provider tests
  without HTTP, 196 with HTTP and media, 68 HTTP loopbacks. Format and
  strict provider Clippy passed in both builds. Reduced normal tree excludes
  `reqwest`, Rustls, native TLS and OpenSSL. Counts overlap;
  this does not establish the restricted sender's resolved feature union.
- [x] [Combined workspace gate](../shared-agent-apis/TODO.md#tests-and-verification):
  direct, bound and admitted calls, ordinary text and tool follow-up, refusal,
  progress then empty final, poisoned output and paid-but-unattached results.
- [x] In-memory Agent tests: media first, adjacent parts, incremental UTF-8 text
  writes, image-only completion, WebM audio/text/video, missing required kinds,
  denied delivery and byte overflow. Stock HTTP input and schema loopbacks.
- [x] `python3 -B examples/sdk-client/test_responses_input.py --aw target/debug/aw`
  passed: ordered image, audio and video inputs, private tool replay, five
  schema codecs, snapshot policy and pre-dispatch refusals on loopback.
- [x] Decoder tests: buffered and fragmented Chat, non-Chat terminal, late
  data, ambiguous usage, split duplicate arguments, non-executable rejection
  and observation retained on late failure or drop.
- [x] Workspace review regressions: effective media and tool-history limits,
  fragmented native refusals, malformed sibling IDs, conflicting charges,
  original writer failures and rejected-stream usage without retry authority.
- [x] A1 `cargo test -p aw-agent-core --features prompt-media --test generation`
  (8) and `--no-default-features` (3), plus malformed fragments in the
  library. One-byte PNG chunks, interleaving, missing part, refusal,
  cancellation and false non-dispatch; no accepted prefix or retry.
  Five fresh debug processes per case, 512 KiB accepted through the Agent
  in 4 KiB chunks: median peak RSS 8,992 KiB for text, 7,976 KiB for
  448 KiB silent WAV plus 64 KiB caption. Whole-process observations,
  not an allocation guarantee or HTTP benchmark.
- [x] A1 `cargo test -p aw-providers --features prompt-media --lib`
  (194) and seven selected `aw-cli --test http_providers` loopbacks:
  Gemini, Ollama and Responses completion, calls, media input and usage
  on rejected replies. Unexpected output tests include fragmented bodies.
- [ ] Before broader enablement, verify codec-specific bounds and per-send
  settlement with the actual restricted sender.
  No live endpoint or release qualification.

- [x] [One-shot CLI](../../docs/CLI.md) in Full and lightweight builds.
  Bare stateless and Minimal compiled. Minimal with `prompt-media,structured-output`
  passed 148 CLI tests and loopback ordered media, tool follow-up, snapshot,
  strict answer, refusal and open-stdin checks. Full passed
  `examples/sdk-client/test_responses_input.py`, including five strict codecs.
  Both loopbacks checked an approved template with an image and rejected
  incompatible MCP resource tools or multiple Ollama captions before peer
  startup. Memory-only; no new durable or live-provider claim.

Offline root development shell; each Cargo command used `-j 2 --offline --locked`:

- [x] `cargo test -p aw-providers --features prompt-media -p aw-inference -p aw-agent-core --lib`:
  94, 55 and 150 passed respectively; one core test ignored.
  `cargo test -p aw-host --features harness --test optional_components` 4/4.
  Provider library 94/94 repeated after adding price scopes.
- [x] `cargo test -p aw-cli --test http_providers` 10/10; two connections
  at one root, model-specific refusal, unchanged grants and actual loopback
  request. `cargo build -p aw-cli --bin aw` passed. Private empty XDG CLI
  check: shared rate → isolated zero on one name → shared rate after
  removal → unknown after removing the shared rate.
- [x] `cargo fmt --all -- --check`, scoped `git diff --check`,
  `cargo clippy -p aw-cli --test http_providers --bin aw -- -D warnings`.
  `cargo check -p aw-cli --no-default-features --features minimal` passed
  with the two existing unused functions in `src/lib.rs`.
- [x] `python3 -B examples/sdk-client/test_web_approval.py --aw "$PWD/target/debug/aw" --chrome "$(command -v google-chrome)"`:
  loopback Chrome coding, approval, lost reply and reopen passed.
  Retained daily executable untouched.

### Named profiles and OpenRouter inputs

- [x] `cd351534` — Audio-only WebM: `cargo test` with `-p aw-providers --lib` (171)
  and `-p aw-cli --test http_providers` (Full, 63). The silent Opus
  fixture used Chat `input_audio.format=webm`; Responses refused before
  dispatch. The video fixture still used a video part. No media bytes
  in public reports and no assumed price for missing usage detail.
- [x] Named catalog lock, both assignments: four SDK comparisons and
  a loopback CLI run. Only the locked profile used the observed 128-token
  cap; its sibling stayed manual. One discovery GET, six expected calls.
- [x] `e7c87144`: `cargo test -p aw-cli --test http_providers compaction`
  11/11. Shared client, same Actor and model, different accounts: no
  private window transfer; a stale public cut requires explicit reset.
- [x] OpenRouter: `cargo test -p aw-providers --features prompt-media --lib`
  171/171 and `cargo test -p aw-cli --test http_providers` full 63/63,
  minimal 50/50 (two existing unused functions). Provider no-default
  and prompt-image checks, strict provider and CLI Clippy, full CLI
  build and `examples/sdk-client/test_responses_input.py` passed.
  Both APIs withheld ordinary input pricing for missing media detail.
  Responses replayed ordered WebM/text/WAV across a read, with private
  reasoning only on the follow-up. No remote inference or invoice check.

### Stream completion

- [x] On `98005ac1`, Chat and Ollama kept `ok` if the byte past
  32 MiB arrived separately, but lost it when joined to the last
  record. The Chat decoder also lost two output tokens. Process
  only the in-budget prefix. Keep the limit error even with a
  complete SSE marker in the crossing chunk. Never finish a cut
  record or read bytes beyond the ceiling into a decoder.
  Loopback `aw --state-memory-only --output-format jsonl` 9/9:
  both exact-limit controls ran a read. Every one-byte overrun
  failed without a follow-up. Unfinished events yielded no text.
  `cargo test -p aw-providers --features prompt-media --lib`
  164/164, `cargo test -p aw-cli --test http_providers` 58/58,
  stateless 47/47, tool loop 16/16, retry 6/6. Fmt, strict scoped
  Clippy, feature checks, full build, five codecs, attachment and
  structured recovery, both Chrome workflows and PTY 16/16 passed.
  Two existing minimal warnings.

- [x] On `136bfd33`, a malformed UTF-8 line in the same HTTP chunk
  as a complete Chat usage event erased 10/4 tokens and 10,001
  pico-credits. Ollama lost its two output tokens after `done:true`.
  Joining the same bytes also lost the partial answer `ok` on both
  CLI paths. Deliver complete lines in order; keep the attempt
  unconfirmed. Validate the rest of the received chunk before
  accepting an SSE marker, without waiting for a new chunk.
  `aw --state-memory-only --output-format jsonl` 13/13: only the
  clean cases ran a fixture read. Complete prefixes kept `ok`;
  unfinished events stayed empty. A bad line in the same chunk as
  Chat `[DONE]` still failed. `cargo test -p aw-providers --features
  prompt-media --lib` 162/162, `cargo test -p aw-cli --test
  http_providers` 58/58, stateless 47/47, tool loop 16/16, retry
  6/6. Fmt, scoped strict Clippy, feature checks, full build,
  five CLI codecs, attachment and structured recovery, both Chrome
  workflows and PTY 16/16 passed. Two existing minimal warnings.

- [x] Strict Responses: a refusal in another slot discards a valid,
  completed call even if the refusal appears only in the final output
  list. The Agent recorded an incomplete Turn and the meter reported
  a terminal response with 7/2 tokens. No Echo record or second request.
  Six loopback `aw --output-schema` controls passed: aggregate, item,
  content part and refusal event each gave `refused`; an incomplete terminal gave
  `incomplete`. Only the clean case read the fixture and validated on
  a second POST. No decoder change. `cargo test -p aw-cli --test
  http_providers` 54/54, stateless 44/44; provider media library
  162/162, fmt, strict HTTP Clippy and CLI build passed.

- [x] On `d7d5703d`, isolated `aw --state-memory-only --output-print
  --output-format jsonl --provider-profile gemini --tools-mode
  read-only --tools-allow read` sent the fixture marker on a second
  POST after a boolean/object `finishReason` or boolean/array
  `promptFeedback.blockReason` followed by STOP. Echo also ran on
  a malformed intermediate finish. Require strings for supplied
  non-null reasons. Preserve null and unspecified values. Invalid
  feedback is a protocol error even in a structured request; keep
  reported usage without inferring a refusal.
  14/14 CLI controls and ten SSE tail comparisons passed. All four
  malformed CLI cases stop after one POST. Echo keeps the earlier
  counts and text, with no call or follow-up on invalid reasons.
  `cargo test -p aw-providers --features prompt-media --lib` 161/161;
  `cargo test -p aw-cli --test http_providers` 52/52, stateless
  43/43. Tool loop 16/16, provider retry 6/6, fmt, scoped strict
  Clippy, feature checks, full CLI, five codecs, attachment and
  structured recovery, both Chrome workflows and PTY 16/16 passed.
  Two existing minimal warnings.

- [x] `5934f5e0`, isolated `aw --state-memory-only --output-print
  --output-format jsonl --provider-profile gemini --tools-mode
  read-only --tools-allow read`: after a complete STOP event, a late
  candidate with one LF, CR or CRLF still let the fixture read run.
  No newline and a blank separator both failed. A single line ending
  also hid partial JSON and an unfinished usage event. All five now
  fail after one POST. Clean, metadata-only and complete usage tails
  still work (10/10). The Echo fixture checks earlier usage, one
  unconfirmed attempt and no tool record or follow-up on failure.
  `cargo test -p aw-providers --features prompt-media --lib` 156/156;
  `cargo test -p aw-cli --test http_providers` 50/50, stateless
  41/41. Tool loop 16/16, provider retry 6/6, fmt, scoped strict
  Clippy, feature checks, full CLI, five codecs, attachment and
  structured recovery, both Chrome workflows and PTY 16/16 passed.
  Two existing minimal warnings.

- [x] On `eeee649a`, isolated `aw --state-memory-only --output-print
  --output-format jsonl --provider-profile anthropic --tools-mode
  read-only --tools-allow ls` returned a fixture listing on a second
  POST when the tool block omitted `input` and supplied either no
  deltas or an empty fragment. The strict Agent also ran Echo.
  Require an actual object before releasing the call. Both omissions,
  null, partial and conflicting inputs now fail after one POST.
  Explicit `{}`, nonempty input, delta-only JSON, a matching repeat
  and a placeholder plus deltas still execute and replay (10/10).
  Structured length and refusal keep 12 input and 7 output tokens
  without releasing the call.
  `cargo test -p aw-providers --features prompt-media --lib` 156/156;
  `cargo test -p aw-cli --test http_providers` 49/49, stateless
  40/40. Tool loop 16/16, provider retry 6/6, fmt, scoped strict
  Clippy, feature checks, full CLI, five codecs, attachment and
  structured recovery, both Chrome workflows and PTY 16/16 passed.
  Two existing minimal warnings.

- [x] Isolated `aw --state-memory-only --output-print --output-format
  jsonl --tools-mode read-only --tools-allow read` on `bd20f4bf`:
  six malformed proposals returned a synthetic file marker in a
  second POST. Cases: Chat and Gemini index `"1"`, Chat call type
  `false`, Ollama `"custom"` with a function, Gemini role `false`
  and numeric function ID. Each now fails in one attempt and one POST.
  Three omission controls kept their valid two-request tool rounds.
  Fragmented Chat with null or valid fields still executes Echo.
  Malformed fields give one unconfirmed attempt, the earlier usage,
  no tool record or follow-up. Legacy Gemini pairing still works.
  `cargo test -p aw-providers --features prompt-media --lib` 156/156;
  `cargo test -p aw-cli --test http_providers` 48/48, stateless
  40/40. Tool loop 16/16, provider retry 6/6, fmt, scoped strict
  Clippy, feature checks, full CLI, five codecs, attachment and
  structured recovery, both Chrome workflows and PTY 16/16 passed.
  Two existing minimal warnings.

- [x] On `c750e169`, Ollama released Echo and made a second POST in
  two cases: a contradictory second terminal record and a lone
  `done_reason:false`. Chat and Ollama mapped that value to `stop`.
  Now it gives `other`; omission and null retain ordinary compatibility.
  A native tool round waits for HTTP body completion. An extra record
  with or without a final newline leaves one unconfirmed attempt,
  the first visible text and count, no tool record and no follow-up.
  Whitespace after the sole stop still allows Echo and its follow-up.
- [x] Isolated loopback CLI: `aw --state-memory-only --output-print
  --output-format jsonl --provider-profile ollama`. Seven cases,
  one POST each. A complete Content-Length body on an open connection,
  omitted reason and null succeeded. False gave `incomplete`. An extra
  terminal record, junk and a missing HTTP chunk terminator all gave
  `failed` with partial text instead of `completed`.
  Provider media 154/154, HTTP full 47/47 and stateless 39/39, core
  `tool_loop` 16/16, `provider_retry` 6/6, fmt, strict scoped Clippy,
  feature checks, full CLI, five codecs, attachment and structured
  recovery, both Chrome workflows and PTY 16/16 passed. Two existing
  minimal warnings.

### Native Ollama images

- [x] Isolated `cargo test -p aw-providers --features prompt-media --lib`
  118/118, `cargo test -p aw-cli --lib web::tests::local_settings_` 4/4,
  formatting and strict provider Clippy passed. Ordered images, model and
  Cloud exclusions, changed projection and same-MIME replacement on a
  private tool follow-up. Settings reports unknown vision, not support.
- [x] Reproduced a false total with a flat image price and no image-token
  split. After the fix each image-bearing dispatch retains only the known
  fee and output subtotal; the plain next Turn has a complete estimate.
  Isolated provider 118/118, CLI HTTP 24/24 including an admitted model
  refusal, tool follow-up and next-Turn reset with the cache removed.
  Strict Clippy, feature cuts (same two minimal warnings), fmt and full
  binary build passed.
- [x] Rebuilt `target/debug/aw`, isolated `python3 -B` with
  `examples/sdk-client/{test_responses_input,test_web_attachments}.py`
  and `--aw "$AW_BIN"`: captioned or image-only PNG + JPEG, strict
  answer, legacy PNG and pre-dispatch refusals. Chat and Ollama each
  recovered one original private Actor Input after reply loss and restart.
  Reordered files conflicted; exact retries and byte downloads made no
  additional model call.
- [x] `cargo test -p aw-providers --features prompt-image --lib` 118/118.
  Full CLI build, Responses structured receipt recovery, Chrome coding,
  approval, Git Review, cold history and native PTY 15/15 passed.
  Loopback only; no live vision model, invoice or Cloud qualification.

### Native strict answers

- [x] After a successful Echo, Chat and Messages kept the native
  schema and sent `from-tool` on the second POST. Schema-valid tool
  progress (`{"value":1}`) never supplied the answer. An explicit
  normal stop with `{"value":2}` validated only 2; an empty stop
  gave `Invalid`. Refusal and length gave `Refused` and `Incomplete`
  even with valid-looking final JSON. All eight temporary comparisons
  retained one successful tool record and two invocations. Four
  focused HTTP tests passed. Kept the empty Chat stop regression.
  `cargo test -p aw-cli --test http_providers` full 61/61 and with
  `--no-default-features --features structured-output` 56/56.
  Fmt, strict HTTP Clippy, full build and five CLI codecs passed.
  Two existing non-durable warnings. No production change.

- [x] At `e57face6`, visible tools with strict Gemini or Ollama schemas
  yielded a failed Turn and attempt despite zero POSTs. Retained Ollama
  history alone also started a Turn after Echo was revoked, with a strict
  schema or a tool-denied snapshot. Apply request limits to the actual
  projected messages and declarations. Do not filter history, change
  durable Input settlement or skip dispatch checks.
- [x] A scripted provider with a no-tools input limit received a second
  request containing its denied proposal and the refusal. Recheck the
  limit before starting another round; retain the denial and original
  invocation record. Tool loop 16/16 and HTTP 30/30. Revoked Echo:
  both refusals preserved the next Turn ID. Resetting the conversation
  let the same Ollama schema complete. CLI: exit 2, `rejected` then
  `error`, zero POSTs for both adapters.
- [x] Provider media 132/132, Agent core 150 passed (one ignored),
  accounts 18/18, hardening 14/14, journal 14/14, retry 5/5 and host
  optional components 4/4. No change to the bare-schema or frozen path.
  Fmt, strict scoped Clippy, feature cuts (same two minimal warnings),
  full CLI, five codecs and cold receipt recovery passed. After a run
  interruption, Chrome coding, Git Review, cold reopen and native PTY
  15/15 passed on the same binary.

- [x] At `8b2dd3c2` an Options-locked model accepted a bare Responses
  schema and a schema attached after snapshot admission. Local CLI
  sent two loopback POSTs; requiring a missing snapshot masked the
  policy refusal. Both CLI cases now return `invalid_configuration`
  before any Turn, POST or catalog read. The SDK checks an exact-model
  lock under a permissive default. A sibling with permission sends the
  admitted verbosity and strict schema after the cache is removed.
- [x] Isolated CLI with synthetic snapshot facets: a bare schema or an
  image excluded by the row reported `needs_inspection: true` despite
  zero POSTs. With combined options checked in preflight, both match
  the explicit codec: `unavailable`, no inspection or POST.
- [x] Provider media 130/130, HTTP 27/27, fmt, scoped strict Clippy,
  feature cuts (same two minimal warnings), full CLI, five codecs,
  attachment and strict recovery, Chrome coding, Git Review, cold
  reopen and native PTY 15/15 passed.

- [x] Isolated provider media library 114/114 and CLI HTTP 22/22 (commands
  below). Managed codec selection, snapshot refusal, Chat and Messages
  through real Agent tool rounds, plain next Turn, and a refusal alongside
  a tool proposal with usage retained. Formatting and the two strict
  Clippy targets below passed. No live accounts.
- [x] Five-codec build: provider library 115/115, HTTP 23/23, strict
  Clippy, feature cuts (same two minimal warnings), full binary and
  `test_responses_input.py` passed. Isolated CLI: WAV + Chat, WebM +
  Gemini, Messages, Ollama NDJSON, invalid, filtered and truncated
  answers, omitted stops, mismatched codec, missing schema, tool refusal
  before HTTP. Gemini prompt block accepts usage trailers, not later text.
- [x] Reproduced premature Messages failure on truncated tool JSON at
  block close. Wait for the terminal reason. Strict truncation or refusal
  keeps reported usage and drops proposals. A tool stop still rejects
  malformed or conflicting input. Provider library 116/116, HTTP 23/23.
- [x] Combined at `398aec76` (code): repeated fmt, scoped strict Clippy,
  feature cuts (same two minimal warnings), full CLI build and isolated
  five-codec check. `python3 -B examples/sdk-client/test_web_structured.py
  --aw "$AW_BIN"` recovered validated and invalid Responses receipts and
  usage after restart without new inference. Chrome coding, approval, Git
  Review, concurrent review, cold Session and file history passed.
  `tests/native_tui_pty.py` 15/15. Daily build unchanged.

### Device admission

- [x] Revocation during a local metadata read still allowed one device
  reservation and provider poll. Recheck the grant after protocol and
  model callbacks. Either revocation closes the link before another
  callback, receipt or poll. Inference 59/59 including both hooks,
  isolated HTTP-backed worker, fmt, strict inference Clippy and CLI
  codec checks passed.

- [x] DeepSeek thinking with tools: in an isolated duplex worker, a
  missing assistant continuation returned `Unknown` and consumed a
  reservation before any HTTP dispatch. In live SDK snapshot replay,
  the same incompatibility started and consumed a new Turn. Project the
  exact model's replay requirement into local facts. Check reconstructed
  device input before reservation and generation-bearing SDK input
  before `Started`. Keep dispatch-time binding checks. The same ID can
  still be used for compatible input; no new private custody.
- [x] A custom adapter's history-only limit admitted a follow-up after
  a denied proposal even when the model required a continuation. Check
  both restrictions. Without that requirement the follow-up still runs.
  Tool loop 16/16, inference 58/58, isolated HTTP-backed device probe,
  HTTP 38/38 and provider media 141/141 passed.
- [x] At `0174a98f`, a duplex Chat request with a valid historical
  call/result and no schemas reached a model reporting `tools=false`.
  One provider poll and one reserved receipt ended in `Unknown`.
  The same request now gets `Denied` without either. Plain text still
  succeeds with that ID. History with unknown facts and no declaration
  protocol remains valid context. No grant or wire change.
- [x] Reproduced two classification errors during review. Keep
  `AlreadyAttempted` for an admitted duplicate ID even with different
  tool history. A metadata conflict on a fresh ID is a provider failure,
  not a prior attempt. Inference 58/58. Retry 6/6, accounts 18/18,
  tool loop 16/16, provider media 133/133, HTTP 30/30, feature cuts,
  CLI, Chrome recovery and PTY 15/15 passed before the classification fix.
  Repeated inference, fmt, strict inference Clippy, full build and
  `test_responses_input.py` including the stock device flags afterward.

- [x] At `696183cc`, resetting a 64-token connection cap restored 512
  on the Responses loopback. Both 512 and no cap passed a 128-token
  device grant check. With the fix only 96 reached the test pairing
  key. Worker startup also accepted a changed grant before the fix;
  pinned startup now refuses it before creating the ledger or lock.
- [x] Isolated `cargo test -p aw-inference --lib` 56/56; strict
  `cargo clippy -p aw-inference --all-targets -- -D warnings` passed.
  Repeated provider media 128/128, HTTP 25/25, fmt, scoped Clippy,
  feature cuts (same two warnings), full build, `test_responses_input.py`
  with stock device flags, recovery, Chrome coding and review, cold
  reopen and PTY 15/15. No external bridge or live account.

### Live snapshot admission

- [x] Two exact Gemini snapshot IDs, one URL. Local `tools=true`
  projected support even on the bare ID with an observed refusal.
  Selecting that row rejected both an Echo declaration and a matched
  prior call/result without declarations before HTTP. The prefixed
  SDK row omitted the tool fact; both POSTs succeeded, with no
  declarations in the history-only body. Plain text worked on both.
  Four focused HTTP tests passed with the temporary wire comparison.
  Retained the projection and exact admission checks.
  `cargo test -p aw-cli --test http_providers` 60/60, stateless
  49/49, workspace fmt and strict HTTP Clippy passed. Two existing
  stateless warnings. No production change.

- [x] On `8bc42762`, a temporary Ollama case in the isolated
  `cargo test --no-run -p aw-cli --test http_providers` binary
  sent `think: false` without options after reset. SDK parameters
  `["temperature"]` excluded a token cap. An empty list blocked
  both booleans. The provider library's empty-list test passed.
  Removed the probe: a nonempty list does not establish support
  or define a native switch name. No code change.

- [x] Chat and Responses: three SDK Turns had the same public text,
  `[attachment image/png]\ndescribe`. Only the middle Turn supplied
  bytes. Both its initial POST and the Echo follow-up attached one
  PNG to that user message, never to the identical earlier one.
  The next Turn sent all three as text. Meter counts: 0, 1, 1, 0.
  Four independent memory-only CLI comparisons kept two PNGs in
  either order across a fixture read. No adapter change.
  `cargo test -p aw-cli --test http_providers` 58/58; with
  `--no-default-features` 47/47, adding `--features prompt-image`
  50/50 or `--features prompt-media` 51/51. Provider media 162/162,
  fmt, strict HTTP Clippy, full build, five CLI codecs and cold
  attachment recovery passed. Two existing non-durable warnings.

- [x] Messages and Gemini SDK: PNG, text, then a different PNG.
  Check the exact original user blocks, one copy of each image and
  two metered images on both requests. Swapping the PNGs preserves
  the public projection but fails before dispatch. No generation
  override. Four memory-only CLI runs with `--agent-input-media` and
  `--agent-input-text` preserved either order through a fixture read.
  On `090d0f8a`, both standalone HTTP test builds failed to import
  `base64`. Use the existing version as a test dependency, not a
  runtime feature.
  `cargo test -p aw-cli --test http_providers --no-default-features`
  passed 46/46; adding `--features prompt-image` passed 48/48 and
  `--features prompt-media` 49/49. Full HTTP 56/56, provider media
  162/162, fmt, strict HTTP Clippy, full build, five CLI codecs and
  cold attachment recovery passed. Two existing non-durable warnings.

- [x] With an exact-model 1,024-token cap on Chat, `aw model refresh`
  then `aw --model-require-snapshot` sent 1,024 for native `["tools"]`
  or an absent list. An empty list stopped before POST. In contrast,
  SDK `Cache::store` with the normalized facet `["tools"]` rejected a
  new admission without changing the local cap or an earlier selection.
  No policy change. Provider media library 162/162, full HTTP 54/54,
  fmt, provider strict Clippy, CLI build and `test_responses_input.py`
  (five codecs) passed.

- [x] OpenRouter: the exact 1024-token output ceiling leaves the
  personal 1024-token reasoning budget inactive. The sibling sends
  that budget without an output limit. DeepSeek omission assumes
  thinking; Instant sends explicit off even with thinking denied.
  Gemini bare and prefixed IDs sent budgets 128 and 0 on one path.
  Flash admitted 24576, not 24577. An empty SDK parameter list
  refused 24577 on Pro; with the list absent, Pro sent it.
  Messages requires both writer permissions to change or clear a
  manual budget. Three Turns sent 4095, omitted thinking with
  temperature 0.5, then restored 1024.
  CLI Responses refused 257 before dispatch and kept the 256 cap,
  Low verbosity and strict schema through both tool rounds.
  HTTP full 42/42, stateless 34/34, provider media 147/147,
  five-codec CLI, fmt and strict HTTP Clippy passed.

- [x] Loopback Responses: exact High, connection Medium and request
  Low. A snapshot without verbosity refuses inherited High. A permitted
  reset omits verbosity but retains the strict schema, temperature zero,
  effort `none` and 128-token cap. The next Turn restores High.
  Native Ollama sent `think: true`, `false`, `true` across a request
  reset and recovery, never an effort. The SDK fixture supplies a
  low-only effort list, empty controls and a thinking denial separately
  from native discovery. HTTP full 40/40, stateless 32/32, provider
  media 145/145, fmt and strict HTTP Clippy passed.

- [x] At `4020f649`, invalid saved profiles and shared model policies
  printed stderr alone in local memory-only JSONL. So did a SQLite
  Agent reference without per-request settings. A missing model needed
  inspection unless snapshot admission was requested. Report these
  pre-activation refusals through the existing selection error path.
  Do not infer a default from a one-entry model list or reclassify
  errors after Agent activation.
  Provider media 139/139, HTTP 34/34, headless 10/10; fmt, strict
  scoped Clippy, feature cuts (two existing warnings) and CLI build
  passed. Corrected a plain-text probe to allow the existing trailing
  newline on late account failure. All 12 paired JSONL/text checks,
  redacted diagnostics, three positive model selections, five codecs,
  cold recovery, Chrome and PTY 15/15 passed.

- [x] At `42cb5735`, native compatible discovery kept the tool denial
  from `supported_parameters: []` but lost the empty list. DeepSeek
  `instant` reached loopback. Retain the literal empty list on native
  Chat/Responses model routes. Keep public catalogs and nonempty
  names tool-only outside OpenRouter. After refresh, an empty list
  blocks `instant` before POST. Without a list it sends disabled.
  Omission sends no switch. A saved Responses snapshot rejects even
  an in-range cap when no controls are allowed.
- [x] SDK observations with an empty list also admitted both native
  Ollama booleans and Gemini budgets 0 and -1. Reject the transmitted
  controls, not inferred Gemini defaults. No new alias or change to
  effort descriptors. Provider media 141/141, HTTP 38/38, fmt, scoped
  strict Clippy, feature checks, full CLI, codecs, cold recovery,
  Chrome and native PTY 15/15 passed.

- [x] At `1ca51351`, Flash-Lite omission and a reset of an inherited
  zero budget both passed a local thinking denial despite a selected
  SDK default-on observation. Reject that conflict: neither sends off.
  Without the observation omission still works. Zero and `instant`
  remain valid unless reasoning is mandatory. After cache removal
  `instant` sent `thinkingBudget: 0`. Gemini 3 Pro and Preview rejected
  medium locally; a high-only Preview observation excluded low and
  admitted `thinkingLevel: "high"`. Provider media 139/139, HTTP 34/34,
  fmt, scoped strict Clippy, feature cuts (two existing warnings), full
  CLI, five codecs, receipt recovery, Chrome and PTY 15/15 passed.

- [x] At `c8989756`, an SDK-supplied Gemini default-on or mandatory
  reasoning observation rejected temperature 0.4 on a model with no
  local thinking default. Use the same compatibility rule as the native
  codec. A local thinking exclusion still wins; do not infer a new model
  default or synthesize a switch. After cache removal the loopback
  request sent only temperature in `generationConfig`. Provider media
  139/139, HTTP 32/32, fmt, scoped strict Clippy, feature cuts (two
  existing warnings), full CLI, five codecs, cold recovery, Chrome and
  PTY 15/15 passed.

- [x] At `94877336`, the SDK admitted explicit DeepSeek on, off and
  Instant with `supported_parameters: []`. They transmit a switch even
  without an effort. Reject all three against the empty list, not
  omission. HTTP 31/31: after cache removal, omission sent no switch;
  a missing list allowed enabled, advertised reasoning allowed disabled.
  No new parameter alias or nonempty list mapping. Provider media 139/139.
  Fmt, scoped strict Clippy, feature cuts (two existing warnings),
  full CLI, five codecs, cold recovery, Chrome and PTY 15/15 passed.

- [x] At `806b672a`, a temperature-only snapshot rejected deterministic
  Chat `instant` even though the loopback sent only temperature zero.
  A supplied low-only effort list also rejected Messages disabled and
  native Ollama `think: true`. Admission and encoders now use
  `ModelContract::wire_effort`. The resolved preferences stay intact.
  A missing temperature parameter, excluded adaptive effort, mandatory
  thinking and denied thinking still reject conflicting requests.
  Both omission and `instant` also admitted a default-on observation
  despite deterministic Chat sending no off switch. Reject both; a
  default-off observation is still compatible.
- [x] The admitted Chat Turn sent temperature zero without effort after
  cache removal. OpenRouter Chat emitted the native enabled, budget,
  high and `"none"` objects; Responses retained `"none"` with a schema.
  Provider media 132/132, HTTP 29/29, fmt, scoped strict Clippy, feature
  cuts (same two minimal warnings), full CLI, five codecs, recovery,
  Chrome coding, Git Review, cold reopen and native PTY 15/15 passed.

- [x] At `2ff09e72`, a malformed `capabilities.supports` alongside a
  positive tools list replaced a saved tool refusal with `true`.
  Messages also accepted malformed thinking containers. Check both
  parent objects before reading either flag. Missing and null still
  mean unknown. Loopback: four malformed shapes preserved the previous
  refusal. Messages accepted an empty object and a nested false flag
  but rejected arrays and a misplaced boolean. Zero inference POSTs.
- [x] Provider media 130/130, HTTP 29/29, fmt, scoped strict Clippy,
  feature cuts (same two minimal warnings), full CLI, five codecs,
  receipt recovery, Chrome coding, Git Review, cold reopen and native
  PTY 15/15 passed.

- [x] At `c2ed3013`, local memory-only JSONL print wrote profile and
  policy refusals only to stderr. The CLI fixture now checks one v1
  error, exit 2, no inspection, Turn, catalog read or POST. Covered
  malformed and excluded settings, invalid profile and key-env selection,
  incompatible account or Agent selection, and a Flash-Lite Session
  budget of 128 with a valid request for 512. Plain stderr and redacted
  protocol diagnostics verified separately. Provider media 130/130,
  HTTP 27/27, fmt, scoped strict Clippy, feature cuts (same two minimal
  warnings), full build, five-codec CLI, recovery fixtures, Chrome coding,
  Git Review, cold reopen and native PTY 15/15 passed.

- [x] On `b4aff402`, SDK generation accepted invalid Gemini and Azure
  paths. Full CLI JSONL started and settled a failed Turn for a bad
  Gemini ID with or without overrides. URL construction already stopped
  the POST. Now both CLI probes return one `invalid_configuration`
  frame, no inspection, Turn or catalog read. SDK checks include Azure
  64/65 bytes and a valid slash-bearing OpenRouter ID. Flash-Lite
  refused 511; 512 reached the video loopback as `thinkingBudget`.
  Isolated provider media 128/128, HTTP 25/25, fmt, scoped strict Clippy,
  feature cuts (same two warnings), full build, five codecs, attachment
  and strict recovery, Chrome coding, Git Review, cold reopen and native
  PTY 15/15 passed.

- [x] On `fe7c2146`, the CLI published 128 tokens despite malformed
  `top_provider` data. OpenRouter also lost malformed modality evidence.
  Refresh now fails; the CLI still used the prior 256-token snapshot.
  An SDK selection accepted DeepSeek high with no reasoning parameter
  or a low-only list. It now rejects both; high still spans tool calls.
- [x] Messages and Gemini loopback both accepted a different PNG with
  the same public projection on an unmodified request. After binding,
  replacement was denied before dispatch. The original succeeded with
  just two metered calls including the first round. Isolated provider
  media 126/126, HTTP 25/25, fmt, scoped strict Clippy, feature cuts
  (same two warnings), full build, five codecs, attachment and strict
  recovery, Chrome coding, Git Review, cold reopen and PTY 15/15 passed.

- [x] On `a7de9423`, Gemini filtered an embedding-only duplicate and
  published the conflicting 8-token row. Discovery also returned three
  invalid path segments. After the fix `test_responses_input.py`
  rejected both page orders, omitted an unrelated embedding ID and
  used the prior 128-token snapshot without another GET. Isolated
  provider media 126/126, HTTP 24/24, fmt, scoped strict Clippy, feature
  cuts (same two warnings), full build, attachment and strict recovery,
  Chrome coding and review, cold reopen and native PTY 15/15 passed.

- [x] On `a4104d7a`, the CLI posted 513 against a 512-token local context
  and AW accepted an OpenRouter budget consuming all 4,096. Shared
  preflight stopped the POST but initially reported `needs_inspection: true`.
  Rebuilt CLI + `test_responses_input.py`: 513 refused before Agent
  startup (`unavailable`, no inspection); 512 sent without selecting the
  256-token snapshot or refreshing. Checked inherited Messages maximum
  and OpenRouter local, observed context and output boundaries.
  Isolated provider media 125/125, HTTP 24/24, fmt, scoped strict Clippy,
  feature cuts (same two warnings), full build, attachment and strict
  recovery, Chrome coding and review, cold reopen and PTY 15/15 passed.

- [x] Reproduced Chat accepting `"none"` against `[null, "high"]`.
  Now refused. A descriptor naming `"none"` accepted Responses without
  a general reasoning parameter; loopback saw the exact effort, zero
  temperature and strict schema. Repeated isolated media 121/121, HTTP
  24/24, fmt, strict Clippy, feature cuts (same two warnings), full
  CLI and five-codec fixture. Attachment and strict receipt recovery,
  Chrome coding, Git Review, cold history and native PTY 15/15 passed.
- [x] `test_responses_input.py` on `4d8f0002` dispatched after a reset
  removed Flash's inherited `instant` despite a snapshot thinking denial.
  Rebuilt CLI refused before POST, then sent one WebM request with
  inherited budget zero and explicit temperature zero. Same isolated
  provider media 120/120, HTTP 24/24, fmt, scoped strict Clippy, feature
  cuts (same two minimal warnings) and full build passed.
- [x] `test_responses_input.py` against `d25e6dcf`: both bad second pages
  returned success. Rebuilt CLI rejected a numeric Gemini page token and
  a scalar generation-method list. A 128-token video request still used
  the prior two-page snapshot without another catalog read. Isolated
  provider media 119/119 and CLI HTTP 24/24, fmt, scoped strict Clippy,
  feature cuts (same two minimal warnings) and full build passed.
  Chat and Ollama attachment recovery, Responses receipts, Chrome
  coding, Git Review, cold reopen and native PTY 15/15 passed.
- [x] Parameter-list checks: 113/113 provider, 21/21 HTTP, fmt, strict
  Clippy and feature cuts below (same two minimal warnings). A synthetic
  OpenRouter Responses selection rejected an added schema with only
  `response_format`. With `structured_outputs` the Agent sent the strict
  schema, 128-token limit, temperature 0 and low verbosity to loopback
  after cache removal. Effort-only Chat support did not admit a budget.
- [x] Isolated `cargo test -p aw-providers --features prompt-media --lib`
  111/111 and `cargo test -p aw-cli --test http_providers` 19/19 (built
  with `--no-run`, ran the binaries in a private namespace). Covered stale,
  future, wrong model, destination, dialect, manual policy, reasoning,
  output limits and a changed credential. Corrected the first assertion:
  the executor refusal settles a failed Turn, not an outer error. After
  cache removal, both tool rounds passed and the next Turn used defaults.
- [x] `cargo fmt --all -- --check`; `cargo clippy` with `-D warnings` for
  provider media all-targets and CLI HTTP test + binary after fixing three
  pre-existing CLI lints (`ecb11fee`; 15 isolated onboarding and Command
  Center tests passed). `cargo check --no-default-features` for providers
  and CLI with `--features minimal` (same two unused functions). Local only.
- [x] Full `cargo build -p aw-cli --bin aw` and isolated
  `python3 -B examples/sdk-client/test_responses_input.py --aw "$AW_BIN"`.
  Fixed an argument borrow and a generic JSONL error on preflight. Missing
  entry and 257 over 256: `unavailable`, no inference or implicit GET.
  One explicit refresh, 256 on both image/read requests; structured answer,
  audio and video cases passed. Checked CLI help, required print/memory
  flags and manual policy refusal separately.
- [x] CLI Clippy with warnings denied, isolated `cargo test -p aw-cli --lib
  headless::` (10/10), `tests/native_tui_pty.py` (15/15) and the rebuilt
  `target/debug/aw` Chrome coding/approval/reopen fixture above passed.
  Daily build untouched; no live provider.
- [x] Rechecked OpenRouter budgets with no explicit output maximum:
  4095/4096 (local context) and 511/512 (observed output) accepted/refused.
  Provider library 112/112, HTTP 20/20; formatting, strict Clippy, feature
  cuts (same two warnings), full build, media and Chrome fixtures passed.

### Typed contracts and discovery

- [x] `include` cannot hide a duplicate conflict during refresh.
  Temporary full CLI Messages loopback: both orders of active/retired
  for a filtered ID rejected the entire update. The visible model
  kept its 64,000 output limit and admitted 4,096 twice. Widening
  offline showed one original active row at the original timestamp.
  Matching retired rows published the new 1,024 limit: refused 4,096,
  sent 1,024. Eight GETs, three POSTs. Corrected the fixture to expect
  Bearer on a custom Messages root, not the preset header.
  Retained the two-page Gemini comparison in `test_responses_input.py`:
  identical rows passed, a hidden thinking conflict could not replace
  128 with eight. Full build, five codecs, fmt and `cargo test -p
  aw-providers --features prompt-media --lib` 167/167 passed.
  No production change.

- [x] On `20929af3`, `aw model refresh` saved a lower Gemini
  Pro output limit (1,024 → 512), then returned the same budget
  error as offline `model list` because Flash-Lite rejected 128.
  Keep the observation. Label configuration errors building the
  list after publication with `model catalog saved`. Malformed
  discovery still preserves the previous snapshot. No change to
  publication order, eligibility, credentials or error kinds.
  Minimal and full CLI 7/7 each: bad metadata, refresh, refreshing
  and offline list, scope/key isolation and exact lookup. Five GETs
  per build, no inference. `cargo test -p aw-providers --features
  prompt-media --lib` 164/164, `cargo test -p aw-cli --test
  http_providers` 58/58, stateless 47/47, tool loop 16/16,
  retry 6/6, fmt, strict scoped Clippy, feature checks, attachment
  and structured recovery, both Chrome workflows and PTY 16/16
  passed. Two existing minimal warnings. Repeated
  `test_responses_input.py` (five codecs) after moving refresh past
  manual Flash-Lite selection; 12/12 keyless price checks passed.

- [x] On `f4374b83`, a Gemini Pro budget of 128 blocked text and
  JSON `aw model price show` for unlisted Flash-Lite. The same
  endpoint override already gave 3,500 µUSD for 1,000 input and
  1,000 output tokens in `aw model price estimate`. Show the
  saved rate without a generation contract. No listing, refresh
  or grant. Keep policy exclusions and ordinary model lookup.
  Minimal and full CLI 12/12 each: endpoint and named prices,
  zero, removal, text, JSON, compatible detail, no override,
  exclusions, invalid policy and invalid path. Also passed
  `test_responses_input.py` (price-only check and five codecs),
  `cargo test -p aw-providers --features prompt-media --lib`
  164/164, `cargo test -p aw-cli --test http_providers` 58/58,
  stateless 47/47, tool loop 16/16, retry 6/6, fmt, strict
  scoped Clippy, feature checks, attachment and structured recovery,
  both Chrome workflows and PTY 16/16. Two existing minimal warnings.

- [x] Manual and cached setup suggested nested Gemini paths. Replacement
  catalogs also suggested slash-bearing Azure deployments. Reuse native
  path checks in scoped candidate lists, including the CLI fallback
  when the cache is unavailable. Keep bare and prefixed Gemini IDs
  distinct, compatible Chat slashes intact and empty replacements empty.
  No changes to stored observations, model grants or generation policy.
  Provider 147/147, completion 3/3, HTTP 40/40 full and 32/32
  stateless, fmt, strict scoped Clippy, builds, codecs, cold recovery,
  Chrome and PTY 16/16 passed.

- [x] A malformed refresh replaced Chat `reasoning: false` or Messages
  `lifecycle: "retired"` and allowed a loopback POST. Reject invalid
  flags and lifecycle values before cache replacement. Missing and null
  remain unknown. Keep compatible reasoning descriptors opaque outside
  OpenRouter. Both saved denials block the next request without a POST.
  Provider 146/146, HTTP full 40/40 and stateless 32/32, fmt, scoped
  strict Clippy, builds, five codecs, cold recovery, Chrome and PTY
  16/16 passed.

- [x] With an empty cache, a valid Gemini 2.5 Pro budget of 128 failed
  `Cache::detail` and `aw model show` because unrelated bundled 3.x
  models reject budgets. Resolve only the requested ID after merging
  sources. The 3.x selection still fails and a missing ID stays absent.
  List, refresh and whole-profile validation are unchanged.
- [x] An exact-model personal image correction changes Ollama's local
  view but cannot defeat a connection or selected snapshot exclusion.
  With no reported exclusion, the PNG survives an actual tool round.
  Provider media 142/142, HTTP 38/38, fmt, scoped strict Clippy,
  feature cuts, full CLI and five codecs passed.

- [x] Reproduced two bad refreshes on `2282b631`: conflicting rows and
  a malformed output limit both published 1,024 tokens. Rebuilt full
  CLI + isolated `test_responses_input.py`: identical rows accepted,
  both bad refreshes refused; retained 256 over 1,024, rejected 257
  before inference and used 256 across the tool call. Provider library
  113/113, HTTP 20/20; fmt, strict Clippy and feature cuts above passed
  (same two minimal warnings).
- [x] `cargo test -p aw-providers --features prompt-media --lib` 96/96,
  `cargo test -p aw-cli --test http_providers` 11/11 and
  `cargo test -p aw-cli --lib local_settings` 4/4. Includes actual
  loopback request bodies, strict replay rejection, distinct endpoint
  variants, dynamic prices and source vs. local limits.
- [x] Repeated full CLI build, scoped Clippy, minimal check (same two
  warnings), formatting and scoped diff checks above. `npm --prefix web
  run build` and `node --test tests/web*.test.mjs` 205/205.
- [x] Private XDG CLI: typed selection, example config, scoped prices,
  unsupported endpoint refusal, loopback refresh → offline inspection →
  malformed refresh retained the previous snapshot. No hidden requests.
- [x] Repeated the Chrome coding workflow. Isolated `aw web` Chrome
  inspection passed: saved local defaults, on-demand cache check, second
  connection moved with a changed dialect and no key inheritance.
  Separate Team/favicon 404 and Workspace 503 responses in the empty
  scratch workspace; no Settings request or renderer failures.

### Metering and rate coverage

- [x] On `364a8290`, Chat WAV and Responses PNG usage corrected
  five-minute writes from 2 to 0 without reporting total writes.
  With 7 input, 3 media, 0 reads and 2 output, both priced 6 µUSD
  including the request. Omit the 3 potentially overlapping media
  tokens: subtotal 3 µUSD. An explicit total of 0 restores
  10 µUSD; 2 writes leave just the 1 µUSD fee. No new counts or gaps.
  Eight SDK and five HTTP tests passed with temporary comparisons.
  A missing write total also withheld video tokens. A separate
  mixed-audio case kept 6 µUSD for reads, output and a flat image fee.
  Final `cargo test -p aw-providers --features prompt-media --lib`
  170/170, HTTP full/stateless 61/61 and 49/49, core tool/retry
  16/16 and 6/6, fmt, scoped strict Clippy, feature checks, full CLI,
  five codecs, web recovery, Chrome and PTY 16/16 passed. Two existing
  non-durable warnings.

- [x] On `e557bbd8`, a Gemini PNG reply with 7 prompt tokens, 2 image
  tokens, 2 output and 1 cached image token gave a 4 µUSD subtotal
  without the read total. A late total of 1 blocked those same lines.
  Use private cached modality evidence in `Attempt::estimate()`; no
  synthetic counts or new units. Now either case withholds token
  lines. A late read total of 0 is inconsistent. Correcting IMAGE
  to 0 restores 4 µUSD with missing reads; VIDEO:0 does not.
  Without a cache rate the SDK subtotal went from 10 to 1 µUSD
  (request fee only). Unrelated tool or candidate work is not a
  cache split.
  Eight provider and four HTTP tests passed with temporary controls.
  Final `cargo test -p aw-providers --features prompt-media --lib`
  170/170, HTTP full/stateless 61/61 and 49/49, core tool/retry
  16/16 and 6/6, fmt, scoped strict Clippy, feature checks, full CLI,
  five codecs, web recovery, Chrome and PTY 16/16 passed. Two existing
  non-durable warnings.

- [x] On `43a9a92d`, three reads entirely attributed to text still
  hid the token lines on a Gemini PNG request. With 7 input, 2 image
  tokens and 2 output, the pinned tariff priced only a 1 µUSD image
  fee. Now that request totals 8 µUSD with either omitted or zero
  cached image tokens. Two text reads out of three still leave only
  the fee. A positive cached image count also gives `AdditionalWork`.
  SDK controls with missing/zero/two/five image tokens gave a 6 µUSD
  subtotal, totals of 10 and 8, and inconsistent counts respectively.
  Six focused provider and three HTTP tests passed. Kept the mixed
  audio/image regression: checked text plus audio can exhaust reads
  without assuming missing counters are reported zeros.
  `cargo test -p aw-providers --features prompt-media --lib` 169/169;
  `cargo test -p aw-cli --test http_providers` 61/61, stateless 49/49;
  tool loop 16/16, retry 6/6. Fmt, strict scoped Clippy, feature checks,
  full build, five codecs, attachment and structured recovery, both
  Chrome workflows and PTY 16/16 passed. Two existing non-durable
  warnings.

- [x] OpenRouter Chat loopback: pin `alias` and `routed` at 1 and
  2 µUSD/token, remove both prices, report `routed` only at stop.
  Each 4/2 trailer retained 12,000,001 pico-credits. The alias kept
  a 6 µUSD subtotal, only `DifferentModel`, no comparison. Direct
  selection gave 12 µUSD and +1 picoUSD only at explicit parity.
  Three focused HTTP tests passed. Kept the cheaper substituted
  model case in the catalog fixture. `cargo test -p aw-providers
  --features prompt-media --lib` 168/168, fmt and strict provider
  Clippy passed. No production change.

- [x] On `0da8b127`, Gemini reported one prompt token each for
  `OTHER` and `UNKNOWN`, but two cached `OTHER` tokens. A corrected
  trailer left a 4 µUSD subtotal on the live attempt. Now the reply
  and reported 2/2 counts survive, with `InconsistentCounters` and no
  priced lines. Matching 1+1 still gives the 4 µUSD subtotal and
  `AdditionalWork`, never a total.
  The first fix missed late parent counts. Keep the numeric bounds
  of a co-reported pair until its unknown details change. Mixed known
  and unknown details required nine prompt tokens, two uncached;
  eight prompt tokens or eight reads out of nine failed. Corrections
  to split updates still converged. Five focused provider and three
  HTTP tests passed, including overflow, explicit zero and omission.
  `cargo test -p aw-providers --features prompt-media --lib` 167/167;
  `cargo test -p aw-cli --test http_providers` 60/60, stateless 49/49;
  tool loop 16/16, retry 6/6. Fmt, scoped strict Clippy, feature
  checks, full CLI build, five codecs, attachment and structured
  recovery, both Chrome workflows and PTY 16/16 passed. Two existing
  non-durable warnings.

- [x] Manual `catalog` replacement hid the discovery row, not its
  independently saved user price. `include` kept the observation.
  SDK named and reported rates both estimated 5 µUSD for one input
  and two output tokens ($1/$2 per MTok). After named removal,
  manual mode had no quote. Restoring cached discovery gave 5 µUSD
  at 86,400 seconds and `StaleQuote` without a total one second later.
  The simple fixed rate is not itself a freshness check.
  Isolated minimal and full CLI: 15/15 `model show`, `model price
  show` and `estimate` comparisons per build. Named 3,500 and
  shared 3,000 µUSD for 1,000/1,000 tokens with or without discovery.
  One keyless GET per build, no POST; manual refresh denied. No
  provider quote inferred from compatible metadata. Provider media
  library 166/166, fmt and strict provider Clippy passed; two existing
  minimal warnings. No production change.

- [x] On `194c0e2b`, a generic cache-read rate without a separate
  cached-audio rate priced all five prompt audio tokens as uncached
  when reads were missing. Seven input, two output, one request and
  one search at 1 µUSD/unit: subtotal 9 instead of 4 µUSD. The Chat
  usage trailer without fees yielded 7 instead of 2. Neither result
  was a full estimate.
  Five provider and two loopback HTTP comparisons passed after the
  fix. Explicit zero reads restored totals of 11 and 9 µUSD. Seven
  misses restored the audio line, not the missing read count. Two
  reads without a split left only fees; one known cached audio token
  left four uncached. Retained the smaller tariff regression.
  A zero read price is not a zero read count, even when the audio
  line itself lacks a rate. `cargo test -p aw-providers --features
  prompt-media --lib` 166/166, `cargo test -p aw-cli --test
  http_providers` 60/60, stateless 49/49, tool loop 16/16, retry
  6/6. Fmt, strict scoped Clippy, feature checks, CLI build, five
  codecs, attachment and structured recovery, both Chrome workflows
  and PTY 16/16 passed. Two existing non-durable warnings.

- [x] `Pricing`, `ReportedTariff` and isolated `aw model price
  estimate` at $100,000/MTok: 100,000,000 input plus 84,467,440
  output gave 18,446,744,000,000 µUSD. One more token overflowed
  the picoUSD sum. Both line amounts survived; no subtotal, estimate
  or comparison. No change to precision or limits.
  Minimal and full CLI: four JSON/text pairs per build, including
  line overflow and a zero supplied charge. Rejected $100,000.000001
  without changing the saved rate. `cargo test -p aw-providers
  --features prompt-media --lib` 165/165, workspace fmt and strict
  provider Clippy passed. Two existing minimal warnings.

- [x] `e23551c8` plus temporary typed/discovery probes: six tests
  passed in the provider media library. At 11 tokens, an empty
  winning typed band kept 11 µUSD outside the time window and 22
  inside. Explicit zero gave 0/0, explicit base 11/11. Both rule
  orders agreed. Raw OpenRouter overrides absent, null or `[]`
  left base rates intact; a supplied band without a price gave
  `UnresolvedRule` even below its threshold. Keep the raw regression.
  No calculator, discovery or storage change.
  `cargo test -p aw-providers --features prompt-media --lib` 165/165,
  workspace fmt and strict provider Clippy passed.

- [x] On `a61b612a`, ambiguous cache overlap dropped a measured
  flat image fee. Two images at $0.01 plus one $0.02 search left
  only $0.02. Retain the independent $0.04 subtotal. A loopback
  Chat tool request with one PNG, seven prompt tokens, three
  cached and two output now keeps the 1 µUSD image line alone.
  Keep `MissingDetail(ImageToken)` and `AmbiguousOverlap`; no
  total. Competing image rates or inconsistent token counts
  still suppress the image line.
  Corrected an incomplete shell loop before the combined run.
  `cargo test -p aw-cli --test http_providers` 58/58, stateless
  47/47, image-only 50/50 and media-only 51/51. Provider media
  library 164/164, tool loop 16/16, retry 6/6, fmt, strict scoped
  Clippy, feature checks, CLI build, five codecs, attachment and
  structured recovery, both Chrome workflows and PTY 16/16 passed.
  Two existing non-durable warnings.

- [x] On `122e76b7`, a direct SDK `Breakdown` with seven input
  tokens, five audio, two cached audio and no read count priced a
  14 µUSD subtotal despite only two misses. Three known uncached
  audio tokens cannot fit. Report `InconsistentCounters` and no
  token subtotal. Three misses retain 14 µUSD and
  `MissingDetail(CacheReadToken)`, without inferring reads.
  No single HTTP adapter was shown to report both details.
  `cargo test -p aw-providers --features prompt-media --lib`
  164/164, `cargo test -p aw-cli --test http_providers` 58/58,
  stateless 47/47, tool loop 16/16, retry 6/6, fmt, strict scoped
  Clippy, feature checks, CLI build, five codecs, attachment and
  structured recovery, both Chrome workflows and PTY 16/16 passed.
  Two existing minimal warnings.

- [x] Gave two meters each other's connection-scoped cache on
  one endpoint. Pinned both before removing the named override.
  At 1,000 each of ordinary input, output and reads, the shared
  card priced 21,650 µUSD. The named card lacked a read rate:
  18,000 µUSD subtotal, no total. No production change.
  `aw model price estimate --output-json` 8/8 offline including
  zero reads, explicit endpoint scope, removal and another endpoint.
  `cargo test -p aw-providers --features prompt-media --lib` 164/164,
  `cargo test -p aw-cli --test http_providers` 58/58, fmt, strict
  provider Clippy, CLI build and five schema codecs passed.

- [x] On `02fef470`, omitting `content_block_stop` left the meter
  at 7/1 despite a Messages refusal reporting two output tokens.
  A text block also lost a downward correction from 9 to 7. Retain
  usage from recognized stops, not unknown stops. Keep the original
  unclosed-block error even on input overflow. No call or follow-up;
  the 7/2 report yields a 9 µUSD subtotal and no total.
  `cargo test -p aw-providers --features prompt-media --lib`
  163/163, `cargo test -p aw-cli --test http_providers` 58/58,
  stateless 47/47, tool loop 16/16, retry 6/6. Nine loopback
  `aw --state-memory-only --output-format jsonl` controls unchanged:
  only the clean case read the fixture; eight failures had one
  attempt and no CLI usage. Fmt, strict scoped Clippy, feature
  checks, full build, five codecs, attachment and structured recovery,
  both Chrome workflows and PTY 16/16 passed. Two existing minimal
  warnings.

- [x] Chat on `6343ac70`: a nonempty reasoning delta one frame
  before an error left 7 µUSD of input priced. The same delta beside
  the error and 7/2 usage incorrectly priced 9 µUSD. Observe the
  single choice before rejection, not the error body. Both unconfirmed
  reports now keep just 7 µUSD and `MissingDetail(ReasoningToken)`.
  Empty text, an invalid choice index and explicit zero kept the
  9 µUSD subtotal. No total or private content.
  Seven `aw --output-format jsonl` cases: each of five errors kept
  one failed attempt with null usage. Filtered stayed incomplete
  with 7/2. Only the clean case read the fixture and sent a second
  POST. `cargo test -p aw-providers --features prompt-media --lib`
  162/162, `cargo test -p aw-cli --test http_providers` 57/57,
  stateless 47/47, tool loop 16/16 and retry 6/6. Fmt, scoped strict
  Clippy, feature checks, full build, five CLI codecs, attachment and
  structured recovery, both Chrome workflows and PTY 16/16 passed.
  Two existing minimal warnings.

- [x] On `38caeb8c`, Chat co-reported 3 cache hits, 0 misses and
  4 audio tokens without a prompt count. A correction to 0 audio and
  3/2 totals restored a false 5 µUSD estimate. Keep the answer and
  corrected counts, but report `InconsistentCounters` and no subtotal.
  Three audio tokens can overlap the same reads; that control prices at
  5 µUSD after correction. At unconfirmed delivery, 8 combined audio,
  image and video tokens fit 5 hits plus 3 misses, not 5 plus 2.
  Never price a missing prompt from the split.
  Provider media library 162/162; `cargo test -p aw-cli --test
  http_providers` 56/56, stateless 46/46; tool loop 16/16, provider
  retry 6/6. Fmt, scoped strict Clippy, feature checks, full CLI,
  five schema codecs, attachment and structured recovery, both Chrome
  workflows and PTY 16/16 passed. Two existing minimal warnings.

- [x] Gemini on `0e570a2d`: with nonempty thought text, 7 prompt
  tokens and 2 candidate tokens but no thought count, a plain card
  gave a false 9 µUSD total. A reasoning rate left only 7 µUSD priced;
  a reported total of 12 discarded all lines. Keep the independent
  9 µUSD subtotal and report `MissingDetail(ReasoningToken)` in each
  case. A total of 8 is inconsistent. Neither zero candidate tokens
  nor a matching total supplies a thought count. Trailers reporting
  0 or 3 thoughts give 9 or 12 µUSD on the three-rate card. A signature
  and empty thought text alone leave the plain estimate complete.
  Keep the presence flag out of serialized reports and raw usage.
  `cargo test -p aw-providers --features prompt-media --lib` 162/162;
  `cargo test -p aw-cli --test http_providers` 55/55, stateless 45/45,
  tool loop 16/16 and provider retry 6/6. Fmt, scoped strict Clippy,
  feature checks, full CLI, five schema codecs (including Gemini 7/2),
  attachment and structured recovery, both Chrome workflows and PTY
  16/16 passed. Two existing minimal warnings.

- [x] On `eab24657`, Messages reported one cache read and `u64::MAX`
  writes without ordinary input. Correcting the writes to zero with
  2 ordinary input and 1 output gave a false 4 µUSD estimate. Check
  co-reported reads and aggregate writes even without ordinary input.
  The terminal answer and corrected 3/1 counts survive, but the meter
  reports `InconsistentCounters` and no arithmetic. One fewer initial
  write fits exactly and permits 4 µUSD after correction. A lifetime
  included in the write total does not count twice.
  `cargo test -p aw-providers --features prompt-media --lib` 162/162;
  `cargo test -p aw-cli --test http_providers` 53/53, stateless 44/44.
  Tool loop 16/16, provider retry 6/6, fmt, scoped strict Clippy,
  feature checks, full CLI, five codecs, attachment and structured
  recovery, both Chrome workflows and PTY 16/16 passed. Two existing
  minimal warnings.

- [x] SDK `ReportedTariff::token_pricing` on `063601ac` returned a
  14 µUSD estimate for 3 input, 2 output, 1 read and 4 writes even
  with a separate dynamic, free or paid five-minute rate. The full
  tariff reported `UnknownWriteLifetime`. Withhold the simple write
  rate in those cases. No writes still cost 6 µUSD. An explicitly
  zero one-hour count without a separate five-minute price still
  permits 14 µUSD. No change to CLI whole-card estimates.
  `cargo test -p aw-providers --features prompt-media --lib` 162/162;
  `cargo test -p aw-cli --test http_providers` 52/52, stateless 43/43.
  Tool loop 16/16, provider retry 6/6, fmt, scoped strict Clippy,
  feature checks, full CLI, five codecs, attachment and structured
  recovery, both Chrome workflows and PTY 16/16 passed. Two existing
  minimal warnings.

- [x] At `4d708f7a`, `ReportedTariff::estimate` without a timestamp
  returned `UnresolvedRule` even for a timed threshold not exceeded
  or superseded by a higher match. Ten input tokens at the exclusive
  boundary now cost 10 µUSD. Eleven need UTC (33 µUSD at 01:00,
  11 µUSD at 02:00). On a parsed OpenRouter card, eleven input plus
  one output cost 34 µUSD in either rule order despite an unknown
  weekday on the lower band. A possible tie or independent time
  override still needs a timestamp. No quote-freshness change.
  `cargo test -p aw-providers --features prompt-media --lib` 160/160;
  `cargo test -p aw-cli --test http_providers` 52/52, stateless
  43/43. Tool loop 16/16, provider retry 6/6, fmt, scoped strict
  Clippy, feature checks, full CLI, five codecs, attachment and
  structured recovery, both Chrome workflows and PTY 16/16 passed.
  Two existing minimal warnings.

- [x] Messages loopback on `c6201b00` gave a complete 9 µUSD estimate
  for a malformed `server_tool_use` array before or after a reported
  zero. Both now preserve the terminal answer, 7 input, 2 output
  and zero searches, with `InconsistentCounters` and no arithmetic.
  Null kept three searches (12 µUSD); explicit zero corrected three
  to none (9 µUSD). Rates: 1 µUSD per token and per search.
  `cargo test -p aw-providers --features prompt-media --lib` 158/158;
  `cargo test -p aw-cli --test http_providers` 52/52, stateless
  43/43. Tool loop 16/16, provider retry 6/6, fmt, scoped strict
  Clippy, feature checks, full CLI, five codecs, attachment and
  structured recovery, both Chrome workflows and PTY 16/16 passed.
  Two existing minimal warnings.

- [x] On `499e0983`, two rejected tool rounds had incorrect reports.
  Ollama dropped 0 input and 3 output tokens on malformed calls.
  An ordinary Messages refusal left the initial 7/1 instead of 7/2.
  Both now fail with one unconfirmed report, no tool record and no
  follow-up. At 1 µUSD/token the partial subtotals are 3 and 9 µUSD;
  neither is a total. A malformed non-null Ollama count now marks the
  observation invalid. Preserve the Messages stop error even on usage
  overflow. Omitted output on rejection keeps the earlier observation.
  `cargo test -p aw-providers --features prompt-media --lib` 158/158;
  `cargo test -p aw-cli --test http_providers` 51/51, stateless
  42/42. Tool loop 16/16, provider retry 6/6, 17 isolated CLI cases,
  fmt, scoped strict Clippy, feature checks, full CLI, five codecs,
  attachment and structured recovery, both Chrome workflows and PTY
  16/16 passed. Two existing minimal warnings. Repeated provider
  tests, fmt and strict provider Clippy after isolating error fixtures.

- [x] An overflowing Gemini usage trailer left a stale 9 µUSD subtotal
  (7 input, 2 output). The decoder still reports the original limit.
  One unconfirmed attempt keeps the updated prompt, cache and thought
  counts, not the failed sum or any priced lines. Messages also kept
  stale input on overflow and lost independent counts on malformed
  cache writes. Rejected deltas retain the last reported output;
  accepted deltas without a count leave final output unknown.
  `cargo test -p aw-providers --features prompt-media --lib` 154/154;
  `cargo test -p aw-cli --test http_providers` 46/46 and 38/38 with
  `--no-default-features`. Fmt, scoped strict Clippy, feature checks,
  full CLI, five codecs and structured recovery passed. Two existing
  minimal warnings. Before refining omitted output, the broader pass
  (153 provider tests) also covered attachment recovery, both Chrome
  workflows and PTY 16/16.

- [x] Tied winning rates `0.000003` and `3e-6` gave `UnresolvedRule`.
  Compare exact picoUSD for the same units. Eleven tokens now cost
  33 µUSD in either order. A one-picoUSD difference, distinct prices
  below supported precision or an extra zero-priced unit still conflict.
  OpenRouter Responses observations: non-null deferred or server-tool
  details kept a 6 µUSD subtotal and the reported credits, no total.
  With only upstream components, a one-pico-credit contradiction
  blocked comparison but preserved the original charge and full quote.
  Provider media 150/150, HTTP full 44/44 and stateless 36/36, fmt,
  scoped strict Clippy, feature checks, full CLI, five codecs, attachment
  and structured recovery passed. Two existing minimal warnings. Chrome
  timed out opening command output (`remote_workspace_browser.mjs:416`).
  Both workflows and PTY 16/16 passed on the unchanged executable.
  Cause undetermined. No UX or fixture changes. Repeated provider media,
  fmt and strict provider Clippy after refining the credit assertions.

- [x] A cache-write lifetime without an aggregate write count produced
  `InconsistentCounters`. With 7 input and 2 output tokens, including
  two input tokens written for five minutes, Responses now retains a
  4 µUSD subtotal. A matching write total restores 9 µUSD; a smaller
  one still fails. Writes must fit within misses. They cannot overlap
  cached audio but may overlap uncached media.
  The meter wrongly flagged four one-hour write tokens as inconsistent
  with one ordinary input token and three reads in Messages. Loopback
  preserved the answer and 9 µUSD subtotal (reads, writes, two output).
  The reply and meter leave inclusive input unknown. Verified late
  aggregates, per-lifetime zero corrections, cached audio and overflow.
  Provider media 149/149, HTTP full 44/44 and stateless 36/36,
  fmt, scoped strict Clippy, minimal checks, full CLI, five codecs,
  attachment and structured recovery, Chrome and PTY 16/16 passed.

- [x] Responses lost earlier counts when the terminal event omitted them.
  The HTTP reply and meter both lost seven input tokens and missed a
  contradictory total of eight with two output tokens. Keep each latest
  numeric count, including zero, as for Chat. Loopback kept the answer
  and both counts. Only the 8-token total, not 9, flagged
  `InconsistentCounters`. Without a meter, structured refusal retained
  13/2 and incomplete output corrected to 13/0 without tool execution.
  Provider media 147/147, HTTP full 43/43 and stateless 35/35, fmt,
  strict scoped Clippy, feature cuts, full CLI, five codecs, attachment
  and structured recovery, Chrome and PTY 16/16 passed.

- [x] Gemini kept `AdditionalWork` after a corrected candidate IMAGE
  count of zero. Use final known counts; keep omitted siblings and
  positive evidence from unknown labels. With 7 prompt, 2 candidate
  and 12 total tokens, stream loss before the thought or tool count
  caused a false contradiction. Keep the 9 µUSD two-rate subtotal and
  `UnconfirmedStream`, never a complete estimate. An overrun or a
  complete mismatched split still fails. An unknown zero cannot rule
  out earlier tool work. Provider 145/145, HTTP full 39/39 and
  stateless 31/31, fmt, strict scoped Clippy, builds, five codecs,
  attachments and structured recovery passed.

- [x] Chat priced all output as ordinary after a nonempty private
  reasoning delta without a token split (9 µUSD). The same loopback
  now retains only the 7 µUSD input subtotal. High effort alone, null
  and empty deltas, later zero and positive counts, and absent usage
  checked. No private content, marker or inferred count in the report
  JSON. Provider media 143/143, HTTP full 39/39 and stateless 31/31,
  fmt, strict scoped Clippy, builds, five codecs, cold recovery,
  Chrome and PTY 16/16 passed.

- [x] Chat and Responses accepted subset counts that could not fit
  beside the other parent within the reported total. Gemini accepted
  two candidate text tokens in a frame totaling one, then lost the
  contradiction on correction. Check the frame and the final counters,
  not intermediate merges. Even unpriced modalities constrain Gemini
  totals; partial tool details need not exhaust the remainder.
  Exact fits still leave omitted counts unknown. Provider media 143/143,
  HTTP 38/38, fmt, scoped strict Clippy, feature cuts, full CLI,
  five codecs, attachments and structured recovery passed.

- [x] At `be381d19`, an OpenRouter prompt band pricing cached audio
  but not generic reads returned 18 µUSD for an unknown split. Now
  only the 6 µUSD request/output subtotal remains. Verified the
  threshold, explicit zero and all-miss controls. Five reads and five
  audio tokens in seven prompt tokens are ambiguous without a split;
  two overlapping are impossible, three fit. Gemini text and audio
  contradictions survive later corrections; split updates can converge.
  Even without their parent totals, cached text must fit alongside
  audio, and write lifetimes alongside reads.
- [x] Isolated provider media 130/130, HTTP 27/27, fmt, scoped strict
  Clippy, feature cuts (same two minimal warnings), full build,
  five-codec CLI, attachment and strict recovery, Chrome coding,
  Git Review, cold reopen and native PTY 15/15 passed.

- [x] On `9de106df` a smaller reasoning count hid an impossible Chat
  frame and yielded a complete 3 µUSD estimate. Reproduced the same
  problem for Responses media, output and cache subsets and Messages
  write lifetimes. The meter now retains the contradiction and an
  independent late charge. A legitimate split update remains valid.
- [x] Ollama loopback produced a complete 11 µUSD estimate after two
  different model labels before `done`. Now the answer and subtotal
  survive with `ConflictingRoute`, but only the next clean Turn has a
  total. Isolated provider media 127/127, HTTP 25/25, fmt, scoped
  strict Clippy, both feature cuts (same two warnings), full build,
  five-codec CLI and recovery fixtures, Chrome coding and Git Review,
  cold history and native PTY 15/15 passed.

- [x] At `b6aa2d3c`, two OpenRouter executions followed by two
  searches left `AdditionalWork` set; revising two searches to one
  missed the extra execution. Gemini treated tool prompt detail without
  a scalar as contradictory. Now compare the final execution/search
  counts, and check split tool modalities as a lower bound until the
  scalar arrives. Neither a tool proposal nor a tool prompt token is
  a search fee. Repeated isolated provider media 126/126, HTTP 24/24,
  fmt, scoped strict Clippy, both feature cuts (same two warnings),
  full build, five-codec and recovery fixtures, Chrome coding and Git
  Review, cold history and native PTY 15/15. All passed.
- [x] At `71408315` both Gemini (one cached text token) and Chat (six
  misses for seven input) priced all seven as ordinary input with no
  hit count. Now both retain only the 2 microUSD output subtotal, not
  a 9 microUSD total. Late counts and explicit zero checked. Missing
  audio with known cached audio is incomplete, not contradictory.
  Repeated isolated provider media 125/125, HTTP 24/24, fmt, scoped
  strict Clippy, both feature cuts (same two warnings), full build and
  `test_responses_input.py` above.
- [x] Gemini on `45385607`: the [video loopback](../../../tests/http_providers.rs)
  rejected 12 and accepted 9 before the final 3 thoughts (7 prompt, 2
  candidate). The [meter](../../../crates/aw-providers/src/metering/tests.rs)
  priced 8 itemized prompt tokens against 7. Now 12 reconciles, 9 and
  excess detail block all lines, and the reply and independent charge
  survive. Checked late tool counts and partial prompt, cache and candidate
  details. Repeated isolated provider media 124/124, HTTP 24/24, fmt,
  scoped strict Clippy, feature cuts (same two warnings), full build,
  five-codec, attachment, structured recovery and Chrome fixtures above.
  Native PTY 15/15 after exposing system Bash read-only in the namespace
  (one skip without it). Daily binary unchanged.

- [x] Loopback Chat on `a0d4e3d2` accepted 10 prompt tokens, 3 hits and
  8 misses split over two trailers. At `6912d1ef`: `InconsistentCounters`,
  no priced lines, answer and reported charge retained. Split Responses
  updates can converge before the final check. Isolated provider media
  123/123, HTTP 24/24, fmt, scoped strict Clippy, feature cuts (same two
  minimal warnings), full CLI build, five-codec and recovery fixtures,
  Chrome coding and review, cold reopen and native PTY 15/15 passed.
  No live providers or invoice check.
- [x] Reproduced an unresolved rate when two lower bands conflicted
  ahead of a higher match. After the fix: 11 tokens cost 33 microUSD
  in either order, 10 still hit the conflict. Identical winning rates
  agree; conflicting winners remain unresolved. Isolated provider media
  122/122, HTTP 24/24, fmt, scoped strict Clippy, feature cuts (same two
  warnings), full CLI build and `test_responses_input.py` passed.
- [x] Gemini detail validation: reproduced a 12 microUSD complete estimate
  for 8 prompt tokens itemized against 7 on `9e4ae12f`. Same rates and
  consistent counts still give 12. Prompt, cached and candidate overruns
  now give `InconsistentCounters` and no estimate. Isolated provider
  library 114/114 and HTTP 21/21. Repeated the build, lint, feature,
  media, Chrome and native PTY checks below. All passed with the same
  minimal warnings.
- [x] Split usage frames: reproduced Messages 6 instead of 18 input
  tokens and Gemini 2 instead of 5 output on `99257ed9`. Rechecked
  independent counters, explicit zero and an impossible cache miss
  count. The Gemini loopback trailer now gives 2 candidate + 3 reasoning
  tokens, 2 microUSD ordinary output and no full video estimate.
  Isolated provider library 113/113, HTTP 21/21. Repeated fmt, strict
  Clippy, both feature cuts (same two warnings), full CLI build,
  `test_responses_input.py`, `test_web_approval.py` and native PTY
  (15/15) above. All passed; daily executable unchanged.
- [x] Missing media detail (`58f8b341`): reproduced a false 9 microUSD total for a
  loopback Gemini video with only 7 input and 2 output tokens reported.
  After the fix: no total, 2 microUSD output subtotal. Also checked omitted
  vs zero audio tokens, unpriced audio and unknown cache overlap. Repeated
  isolated provider media library (112/112) and CLI HTTP tests (20/20),
  strict Clippy, feature cuts (same two warnings), full build and the CLI
  snapshot/media fixture above.
- [x] `cargo test -p aw-providers --features prompt-media --lib` 103/103.
  Includes cache lifetime and overlap, missing subsets excluded from
  subtotals, exact decimal charges, conditional windows, stale rates,
  credential mismatch, frozen quotes and matching late charges.
- [x] `cargo test -p aw-cli --test http_providers` 12/12. Loopback Chat
  preserved the original invocation and reported credits after a lost
  terminal marker. A second dispatch could not accept the first ID.
- [x] Repeated full CLI build, CLI Clippy, minimal check (same two
  warnings), formatting and scoped diff checks above.
  `cargo clippy -p aw-providers --features prompt-media --lib -- -D warnings`
  passed. Private XDG CLI verified layered rates, nonzero reads/writes,
  rounding 19.75 to 20 microUSD once, exact signed one-picoUSD difference,
  explicit zero charge, unpriced units, precision and count overflow refusal.
  Loopback malformed refresh retained the prior observation.
- [x] Repeated the Chrome coding workflow on the rebuilt debug executable:
  repair, steer, queue, approval despite lost reply, retest, decline, Stop
  and cold Session recovery passed.

### One live Turn

- [x] Gemini signed tool follow-ups: the bare and `models/` forms
  of `gemini-3.8-flash` had the same endpoint and validated contract.
  A temporary WebM probe granted both IDs on one registration. In
  both directions a switch failed before POST; the original ID
  replayed the exact video, signature and result. No signature in
  serialized history. Three provider and three HTTP checks passed.
  Kept the native replay comparison with a matching tool result so an
  incomplete batch cannot mask a model, destination or payload mismatch.
  `cargo test -p aw-providers --features prompt-media --lib` 166/166;
  `aw-cli --test http_providers` standalone media 53/53 and full
  60/60. Fmt, strict provider Clippy and full CLI build passed. Two
  existing standalone warnings. No production change.

- [x] At `7b9a32ee`, revoking the grant inside `supports_tools` still
  allowed a subsequent metadata read before selection failed. Check the
  same grant between callbacks, not just around the pair. No registry
  guard held during adapter code. Raw device adapter checks are unchanged.
  The live control read metadata once; revocation added zero reads.
  Provider retry 6/6, accounts 18/18, hardening 14/14, tool loop 16/16,
  core 150 passed (one ignored), host optional components 4/4, inference
  56/56, fmt and scoped strict core Clippy passed.

- [x] At `8fbe8bf2`, SDK Flash-Lite overrides of 0 with a visible tool
  and 512 with snapshot-backed PNG input both rechecked an inherited
  128-token budget and failed. Reuse the validated request's model facts
  for those checks. No change to Session activation, ordinary metadata
  reads, protocol support, tool grants or dispatch revalidation.
- [x] A CLI snapshot excluding tools previously yielded `started`, then a
  failed attempt with no POST. The Agent now refuses after filtering
  tool declarations, before starting the Turn. This is Agent admission
  (`rejected`, then `error`), not the earlier CLI option check.
- [x] HTTP 29/29, provider media 130/130. Flash-Lite loopback sent
  `thinkingBudget` 0 with Echo and 512 with the original PNG after cache
  removal. The next unmodified Turn still rejected 128. Agent core
  150 passed (one ignored), accounts 18/18, hardening 14/14, journal
  14/14, retry 5/5 and host optional components 4/4. A custom provider
  can still reject a metadata read for visible tools. No metadata
  lookup for the text-only retry.
- [x] Fmt, scoped strict Clippy (including core lib and provider retry),
  feature cuts (same two minimal warnings) and full build passed.
  Corrected the CLI fixture to expect the Agent rejection event before
  the error. Repeated five codecs, receipt recovery, Chrome coding and
  Git Review, cold reopen and native PTY 15/15. All passed.

- [x] Provider library with prompt media 109/109, Agent library 150 passed
  (one ignored), journal 14/14, retry 4/4. Managed writer lists, resets,
  model budgets, mismatched private continuation and retry retention.
- [x] CLI HTTP 18/18. DeepSeek loopback: refusal before Turn, tool round
  with private continuity, next Turn back to Session settings. Rebuilt
  full CLI with private XDG and a dummy Gemini key reference: Flash
  received the request cap and zero budget; Pro zero budget, excessive
  cap, model change and durable mode sent no HTTP. No live account.
- [x] Provider, Agent and CLI scoped Clippy with warnings denied,
  minimal and no-default checks (same two unused helpers), formatting,
  scoped diff and changed doc links passed. Chrome coding, approval,
  lost reply, Git Review, Stop and cold reopen passed on the debug build.

### Managed defaults and personal preferences

- [x] `cargo test -p aw-providers --features prompt-media --lib` 107/107;
  `cargo test -p aw-cli --test http_providers` 17/17. Includes strict
  nested TOML, exact-model locks, narrower delegation, user subscopes,
  forbidden resets, shared ceilings and actual HTTP values.
- [x] Built `aw`; repeated provider and CLI Clippy with warnings denied,
  minimal and no-default checks (two existing unused functions), formatting
  and scoped diff checks. Corrected unknown nested field handling and the
  loopback fixture's TOML syntax before the passing runs.
- [x] Private XDG/loopback CLI: no config, one-line preference, example
  parsing, scoped inspection, permitted shorthand, refusal before HTTP
  for bounds, direct flags, locked fields, reset and compaction. Live PTY:
  rejected replacement kept the prior Session value; reset restored the
  personal project value, no dispatch or config edit. Local coverage only.
- [x] Rebuilt the isolated provider Settings changes with `npm run build`;
  only `web/dist/app.js` changed. Other UI work is separate.

### Layered model policy

- [x] Azure loopback, both Chat token fields: `deploy-1` sent its
  128 ceiling, 64 on request and 128 after reset. Both a 129 request
  and `--model-require-snapshot` failed before a Turn. Uncapped
  `deploy-2` accepted 129.
  Full CLI `--state-memory-only --output-print --model-request`:
  12 POSTs, four refusals, no GET. Three focused SDK tests passed.
  `cargo test -p aw-cli --test http_providers` full 61/61, stateless
  49/49. Fmt, strict HTTP Clippy and full build passed. Two existing
  non-durable warnings. No production change.

- [x] Exact-model `max_tokens` reset under an 8,192 ceiling:
  Messages sent its lower default of 4,096; Chat resolved 8,192,
  failed admission against 4,096 and sent 8,192 once the observation
  allowed it. Both sent an explicit replacement of 8,192. At a
  3,072 ceiling both sent 3,072. Every next ordinary Turn sent the
  original 2,048. Four focused HTTP tests passed, including 12
  loopback requests in the temporary comparison. Retained the policy
  and admission cases. `cargo test -p aw-providers --features
  prompt-media --lib` 168/168, fmt and strict provider Clippy passed.
  No production change.

- [x] Under a 4,096 shared ceiling and inherited 2,048 preference,
  a personal reset alone sent Messages 4,096/3,072 (cap/budget).
  With an inactive 8,192 replacement, with or without reset, it sent
  2,048/1,536 and rejected 3,072 before dispatch. Valid replacement:
  3,584/3,072. TOML and wire probes confirmed `User` versus
  `UserWorkspace` provenance; request-only budget permission did
  not grant a cap reset. Five provider and three HTTP tests passed
  with temporary comparisons. Retained the smaller cap regression.
  `cargo test -p aw-providers --features prompt-media --lib` 165/165,
  fmt and strict provider Clippy passed. No policy change.

- [x] Same-ID account replacement inside the binding callback invalidates
  the old lease. Model selection cannot overwrite the replacement or add
  a model to it. Workspace New refuses a selected dormant JSONL Session,
  keeping its ID, policy and pending method without opening SQLite.
  Core delegated 10/10, accounts 19/19, SDK 16/16, CLI owner/selection
  17/17, JSONL store 7/7 and compaction 5/5 passed, including
  reopen after 520 Turns. Fmt, scoped strict Clippy, full CLI and
  four lifecycle PTY cases passed.

- [x] A fresh main route to another account or model left an unconsumed
  selection and an `Unknown` Actor Input. A matching route replaced the
  provider and sent `max_tokens: 512` instead of the Session's 96. Check
  the bound target and destination before fixed or affinity admission; check
  all possible working targets before classification. Reuse the live
  registration. No changes to retry, worker or participant authority.
  Verified `aw` owner/selection checks (16), `aw-store --features routing`
  routing (11) and retry (5), core routing (4), harness admission (6),
  Actor and participant dispatch, HTTP (40), and 13 native loopback cases.
  Refused routes produced no POST, routing receipt or Actor Input.
  Cold route-once resume with the same or a separate classifier used
  the new Session cap (80, previously 96) without reclassification.
  An incompatible model left the preference and both receipts intact.
  Formatting, strict CLI Clippy, durable and routing checks, RPC,
  five codecs, recovery, Chrome and PTY (16/16) passed.

- [x] Dropped a native owner after Input acceptance but before a Run.
  On `0308d58f`, after explicit inspection the same rendered prompt
  at the unchanged Turn still recorded an unused fixed decision or
  made a classifier POST before duplicate-ID refusal. `route_once`
  also established affinity reused by different text. Holding an
  otherwise idle Agent similarly allowed a decision or classifier.
  Check current Agent admission and exact Input identity before fresh
  routing, in the same owner/epoch snapshot as Session-wide custody.
  Inspection never frees an ID. No change to retry forks, transactional
  admission, or existing paid results.
  Six focused owner tests with temporary probes and three full CLI
  loopback Sessions passed: fixed, per-prompt and route-once. No POST,
  route, attempt or affinity on a duplicate. Reopening admission and
  changing the text at the same Turn worked. The original text worked
  at Turn 2, with route-once reusing only the accepted preference.
  Seven process-loss comparisons passed. Selected
  `cargo test -p aw-store --features routing`: integration 38/38,
  library 50/50. Harness admission 6/6, core routing 4/4, CLI
  owner/delegation 19/19 and Actor/headless 13/13 passed. Fmt, strict
  Store/CLI Clippy, Store no-default, CLI durable/routing, five codecs,
  web recovery, Chrome and PTY 16/16 passed. Existing durable/routing
  warnings (3/2). No pre-cutover model pause seeded.

- [x] Interrupted the native SQLite client after a complete loopback
  POST, before any reply. On `96feecbe` the Run recovered but the
  Actor Input remained `Dispatching`. Identical input left a second
  fixed decision or sent a classifier POST before refusal. `/retry`
  forked and recorded approval without admitting attempt 2. Check
  Session-wide Input custody before routing, retry fork and approval;
  retain transactional admission. No automatic disposition.
  After explicit owner `query_input` → `inspect_input` → `query_input`
  on the original branch, retyping made a fresh operation; `/retry`
  made attempt 2 of the original operation from its pinned head.
  Both used the live 80-token cap (originally 96). The unknown first
  receipt survived both paths and another cold open.
  Verified seven synthetic process-loss cases with the full CLI, compat
  PTY, loopback HTTP and read-only SQLite checks after owner exit.
  No second POST, new decision, fork or authorization while blocked.
  Selected `cargo test -p aw-store --features routing` integration
  37/37 and library 50/50, harness admission 6/6, core routing 4/4,
  CLI owner/delegation 19/19 and Actor/headless 9/9 passed. Fmt,
  strict Store/CLI Clippy, Store no-default, CLI durable/routing,
  five codecs, web recovery, Chrome and PTY 16/16 passed. Existing
  durable/routing warnings (3/2).

- [x] Recovery offered manual retry and wrote `waiting_user` for a
  disabled or exhausted autonomous policy. Interactive authorization
  accepted a second attempt under a one-attempt limit even though
  final admission would refuse. Check the stored policy at recovery
  and authorization. Keep the unknown attempt; no historical rewrite.
  Removing the offer alone made native SQLite `/retry` issue a 17th
  POST as a fresh operation or retry an older offer. Match the last
  visible Turn's exact Run, including refusals and consumed hints.
  Loopback now stops at 16 unknowns, one route, 15 authorizations
  and no schedule. With an older identical prompt still open, the
  refusal leaves its offer untouched. A later tool-free incomplete
  answer can still be retried as a new operation.
  `aw-store --features routing`: 22 integration and 29 unit checks
  passed, including process loss before settlement and before branch
  attachment. Harness admission 6/6, owner and recursive delegation
  17/17, SQLite Actor and participant checks, 14 isolated native
  retry scenarios, fmt, scoped strict Clippy, feature checks, full
  CLI build, five codecs, browser and attachment recovery, Chrome
  and PTY 16/16 passed. Three existing durable-only warnings.

- [x] A project approval failure after a native SQLite retry fork
  left the next ordinary prompt bound to the failed operation.
  Identical text authorized attempt 2; different text was refused.
  Check project trust before the fork and again at submission. Pass
  the retry ID with that command only. An incomplete answer without
  a hint also applied the default template twice in both builds.
  Reuse the already rendered Turn prompt without skipping approval.
  Cold full-CLI `/prompt:NAME` and `/skill:NAME` also failed with
  `agent missing` before any POST. Initialize the Agent after
  validating the selected resource, as for ordinary input.
  `aw-cli`: owner/selection 20/20, headless 10/10, project resources
  3/3, SQLite Actor and participant checks passed. Full and minimal
  model RPC, 23 isolated retries, five codecs, attachment and structured
  recovery, Chrome and PTY 16/16 passed before the named-command fix.
  Final checks: 18 owner/compaction tests, first prompt and skill
  on both builds (memory and persistent), both template RPCs, seven
  full-CLI retry comparisons, fmt, strict CLI Clippy, durable check
  and PTY 16/16 passed. Existing minimal/durable warnings remain.

- [x] A Session append member could record `llm.retry_authorized`
  for someone else's operation. Align interactive preview and
  authorization with the original-actor check at admission. Preserve
  ordinary read access. No provider dispatch in the Store trials.
  On a recovered `waiting_user` operation, explicit trusted binding
  and begin admitted attempt 2 both with and without a separate
  authorization event. The host must confirm first; the schedule
  cannot prove that step. No change to durable states or claim scope.
  Verified no claim a microsecond early, one at the due time, and
  claimant-only abandonment restoring the same deadline. Reclaiming did
  not advance the attempt. `aw-store --features routing`: 30 selected
  integration checks passed (private two-AwNode fixture ignored),
  29 unit passed. Harness admission 6/6, owner and delegation 18/18,
  SQLite Actor, participant and web receipt checks, 14 isolated retries,
  fmt, strict Store and CLI Clippy, feature checks, full CLI, five
  codecs, recovery, Chrome and PTY 16/16 passed. Three pre-existing
  durable-only warnings.

- [x] An interrupted write reported `retry_scheduled` without a due
  time. The Store then allowed explicit autonomous scheduling before
  inspection. Recovery also scheduled a child with no effects of its
  own while its parent's delegation required inspection.
  Both paths now check reconciliation. A parent's acknowledgement
  does not clear a recursive child's own hazard. Recovery reports
  `effects_unknown` without attributing the parent's effect to the
  child. Acknowledgement alone does not schedule; explicitly scheduling
  the inspected write retained one attempt and the policy backoff.
  Isolated `aw-store --features routing` retry, recovery, delegation,
  Queue, hazard and routing checks passed (17 integration, 27 unit),
  as did harness admission (6/6), owner and recursive delegation (16/16),
  Actor and participant checks and all 13 isolated interactive retry
  cases. Fmt, strict Store and CLI Clippy, feature checks, full build,
  five codecs, cold recovery, Chrome and PTY 16/16 passed. Three existing
  durable-only warnings.

- [x] Native SQLite `/retry` reinstalled the saved provider, losing the
  Session cap and sending to the old endpoint after a transfer. A changed
  model could fail only after a fork, authorization and Actor Input.
  Check the bound selection before forking and again before authorization.
  Use the journal's stable identity fields, original consumed route and
  active destination. Keep the new Agent's exact grant and settings.
  A second lost response or a switch interrupted after forking could
  leave the next attempt blocked by the same branch name. Give each
  explicit fork a fresh name; never overwrite or resume a prior fork.
  Verified 13 isolated PTY/SQLite retry cases: unchanged and resumed
  caps (96 and 80), changed model, endpoint or allowlist refused with
  no new branch, authorization, Actor Input or POST. Corrected selection
  reused the hint. A third attempt kept two unknowns and one consumed
  route; the 17th was refused. A pre-existing fork stayed untouched.
  Owner/selection 17/17, Store routing, retry and recovery 20/20,
  core routing 4/4, harness 6/6, HTTP 40/40, Actor, participant, headless,
  strict Store and CLI Clippy, fmt, feature checks, RPC, five codecs,
  recovery, Chrome and PTY 16/16 passed.

- [x] Workspace ignored unsupported compaction and sent drafts to the
  default account despite a missing or different selector. Check the
  method and use the live selection before dispatch. Preserve rejected
  drafts and the next Turn ID. Reject same-user Actor mismatches before
  submission, not after creating an `Unknown` Input receipt. Verified
  same-draft recovery, participant authority, compaction, CLI, browser
  recovery and PTY (16/16).

- [x] `/model` replaced a same-ID server registration with the personal
  provider, owner and payer. A 129th ID also poisoned later allowed
  switches. A shared default could grant a new model to another user.
  Check both live grants when selecting under a replacement.
  Only the original local personal registration may publish an extension;
  compare the grant revision again at publication. A rejected change
  leaves the cached descriptor intact. Reselecting a model keeps its
  exact lease and menu; revocation cannot be undone by model selection.
  Discard pending compaction when saved activation drops an explicit
  account selector, not on a rejected activation.
  Core 150 passed (one ignored), SDK 16/16, accounts 19/19, delegated
  10/10, host 4/4, CLI owners 12/12, HTTP 39/39, both CLI and RPC cuts,
  same-model PTYs, strict scoped Clippy, fmt, codecs, recovery, Chrome
  and full PTY 16/16 passed.

- [x] A rejected memory-only `/model-policy` edit replaced the bound
  shell Agent after publishing its replacement Job runtime. Restore
  history on the candidate first. The binding guard still rejects the
  transfer; the original Agent, policy, Job runtime, router slot and
  tool authority remain. No Job or model needed for the regression.
  Full owner checks 12/12, compaction HTTP 7/7, fmt, strict CLI Clippy,
  RPC, codecs, cold recovery, Chrome and PTY 16/16 passed.

- [x] Full memory RPC and Workspace accepted Flash-Lite with a
  128-token thinking budget. Workspace also accepted an excluded Pro.
  Resolve the candidate before changing the Agent, model or pending
  compaction. RPC still requires an allowlisted ID. Verified full and
  minimal RPC without Turns, Workspace owner 7/7, headless 10/10,
  fmt, strict CLI Clippy, all CLI cuts, five codecs and PTY 16/16.

- [x] Exact-model wire coverage: moving a DeepSeek listener drops the
  connection's 32-token rule, applies the bound Chat ceiling 128 and
  retains `max_completion_tokens`, disabled thinking and no usage option.
  Changing to deterministic Chat selects 256, `max_tokens`, usage and
  zero temperature. Both reject cap + 1. A Messages output reset allows
  budget 4,095 under restored 4,096, not under the saved 2,048. OAuth
  advisory 96 still fails context 64 before omission; 64 fits.
  Gemini bare and prefixed IDs have separate limits and snapshot identity
  but one URL segment. Flash-Lite dynamic budget -1 needs thinking and
  reaches the wire unchanged after cache removal. HTTP 38/38 full,
  30/30 stateless. Fmt, scoped strict Clippy, full CLI, codecs,
  recovery, Chrome and PTY 15/15 passed.

- [x] At `8be964cd`, both SDK server-account selection and replacement
  accepted a Chat profile with incompatible Responses options on a sibling
  model. Validate the original profile after persisted account checks,
  before publication. A denied endpoint still wins and a missing account
  still returns false on registration. No secret lookup or fallback.
  Passed execution policy 4, OIDC 3, credential store 5, accounts 18,
  providers 139, HTTP 35 (including API moves), fmt, scoped strict Clippy,
  minimal and durable checks, full CLI, six OAuth refusals,
  codecs, cold recovery, Chrome and PTY 15/15.

- [x] At `86bebe64`, SDK OAuth registration replaced a live account
  with each of three profiles that failed `Profile::validate`: a second
  credential source, a missing host ID or unsupported Responses options
  on a sibling model. Share one constructor for executable OAuth profiles.
  Validate before connector lookup, with the original profile at dispatch.
  An invalid replacement leaves the selected grant usable. Withdrawal
  with no effective models still requires an OAuth reference and Responses
  kind, not a live connector. In-memory connector metadata only; no refresh.
  Passed execution policy 3, OIDC 3, accounts 18, providers 139, HTTP 34,
  fmt, scoped strict Clippy, minimal, OIDC-only and full builds/checks,
  six OAuth CLI refusals, codecs, cold recovery, Chrome and PTY 15/15.

- [x] At `ee79c011`, a saved personal Messages or OpenRouter budget
  of 2,048 or 3,072 under an explicit 2,048-token ceiling prevented
  model selection. Treat an otherwise valid personal budget at or over
  the ceiling as inactive, retaining inherited options and provenance.
  A lower output preference is not a shared bound.
- [x] Provider media 139/139, HTTP 30/30. All 18 loopback CLI comparisons
  passed. Both codecs sent a 2,048 output cap and the inherited 1,024
  budget, or a permitted personal 2,047. Conflicting output preferences,
  Session and request edits, malformed budgets and incompatible option
  types returned `invalid_configuration` before a Turn or POST.
- [x] The first filter also hid invalid combinations. Seven more
  comparisons reproduced a POST after a conflicting temperature, effort
  or smaller maximum in the same patch, or a Messages budget too large
  for any output maximum. Leave those settings to native validation.
  All seven now fail before dispatch. Repeated the full 25 cases,
  library and HTTP tests, fmt, strict scoped Clippy, feature cuts
  (two existing warnings), full build, five codecs, receipt recovery,
  Chrome and native PTY 15/15.

- [x] At `08e6ac30`, clearing raw OAuth tuning fields after validation
  exposed a 512-token policy ceiling instead of the admitted 64. A
  different model still encoded 96 and temperature 0.5. Clearing a
  temperature could also invalidate a sibling model after refresh.
  Keep the original profile. Omit advisory tuning from the generation
  contract after resolution, not by mutating the profile. Refuse
  unenforceable settings before credential resolution.
- [x] A fully delegated list initially caused a false refusal. Check the
  effective writer restriction, not just whether a list exists. Trace
  Session edits independently of diagnostic source collection. Provider
  media 137/137 including the credential-free request body, original
  metadata, ordinary Responses, Session reset and model-specific checks.
- [x] HTTP 30/30. Six isolated CLI cases (bounds, lock, two Session
  values, request) returned one `unavailable` error before a Turn, exit
  2 and no inspection. Stock device run rejected a saved 64-token OAuth
  preference as missing a wire cap before pairing. No account access,
  provider traffic outside loopback or real token refresh. Fmt, scoped
  strict Clippy, feature cuts (same two warnings), full CLI, five codecs,
  cold receipt recovery, Chrome workflows and PTY 15/15 passed.

- [x] At `56f88283`, changing only the URL dropped unmanaged
  `policy.defaults` but kept direct profile fields. Chat lost its 512
  token cap and 0.25 temperature. Gemini restored 4,096 and 0.75 instead
  of 128 with a temperature reset and thinking disabled. Preserve only
  connection generation preferences and their resets across this move.
  Keep managed defaults, credentials, model-specific settings, discovery
  and trust at the original destination. Bound selectors remain separate.
- [x] Provider media 135/135, HTTP 30/30 and nine CLI loopback
  comparisons. Chat kept 512 and 0.25, Gemini sent 128 and budget
  zero without temperature. Verified individual resets, `all`, generic
  effort, shared override, identical URL, managed and direct controls.
  No inherited key or catalog read. No migration of managed settings;
  direct profile fields and bound Session policy keep existing semantics.
- [x] Fmt, strict scoped Clippy, feature cuts (same two warnings),
  CLI, five codecs, receipt recovery and native PTY 15/15 passed.
  Chrome twice failed the open command output assertion after steering
  and queueing. The unchanged binary then passed both browser workflows.
  Intermittent, cause undetermined. No UX or fixture changes.

- [x] At `48a3e97d`, deterministic Chat accepted omission or explicit
  zero under an exact-model [0, 1] temperature range. Resetting the
  field or all generation settings failed before dispatch, and a
  personal reset lost its source. Check the reset against the same
  fixed zero as the final request. Preserve locks, explicit replacements
  and the distinction from ordinary Chat with no temperature default.
- [x] Provider media 133/133: User, Session and request attribution,
  zero-excluding bounds, locked writes, ordinary Chat and replacement
  controls. HTTP 30/30. Full CLI loopback: all 15 comparisons passed.
  Both deterministic resets sent zero once. A locked reset or ordinary
  Chat reset without replacement produced one `invalid_configuration`
  frame, exit 2, no Turn, inspection, POST or discovery.

- [x] `cargo test -p aw-providers --features prompt-media -p aw-agent-core -p aw-inference --lib`:
  providers 105, core 150 (one ignored), inference 55 passed.
  `cargo test -p aw-cli --test http_providers` 17/17 and
  `cargo test -p aw-cli --lib jsonl_compaction` 2/2. Includes policy
  order, exact-model resets, capability limits and actual HTTP dispatch.
- [x] `cargo test -p aw-cli --bin aw`: 440 passed, one ignored, synthetic
  Git fixture failed without the signing socket. Reran only
  `remote_git_projection_retains_inventory_and_immutable_review_identity`
  with [test-only Git isolation](../../docs/BUILD-STATUS.md): passed.
- [x] Rebuilt `aw`. Private XDG/loopback CLI: narrowed refresh → broader
  offline view without another GET, manual replacement, workspace/project
  precedence, denied model and endpoint override, wire token and temperature
  values. PTY: history survived live edits; reset and `/new` isolation passed
  for memory, JSONL and SQLite. Repeated the Chrome coding/approval/reopen
  workflow. No live provider or remote policy transport tested.
- [x] Provider and CLI Clippy with warnings denied, minimal and no-default
  checks (same two unused functions), workspace formatting after wrapping
  one error message, scoped diff and provider documentation links passed.

### Live and remote compaction

- [x] Standalone settlement recovery with Echo granted: replayed all
  seven items in order plus the new prompt, including a retained
  call/result and encrypted reasoning before the cut. No tool record
  or extra round. Neither the receipt, meter report nor public history
  exposed the private markers.
  A temporary five-POST comparison also checked the actual Echo call
  ID. Only a fresh proposal executed, adding just its own result to
  the follow-up. Three focused tests passed. Retained the mixed window
  in the existing stale-application test. `cargo test -p aw-cli --test
  http_providers` 60/60, stateless 49/49, fmt and strict HTTP Clippy
  passed. Two existing stateless warnings. No production change.

- [x] On `54ff2f8c`, eight more in-band streams released the read
  result on a second POST. With an omitted or null `content_index`,
  both kinds of completed text could point to a compaction or absent
  slot. The metered Echo case also completed with a tool record.
  Require an assistant message for indexed nonempty text even without
  a part number. Do not guess a part or compare it to a whole message.
  Isolated JSONL `aw --tools-mode read-only --tools-allow read`:
  51/51, 30 conflicts stopped after one POST, 21 compatible streams
  replayed the correct suffix. Echo failures retained 7/2 unconfirmed.
  `cargo test -p aw-cli --test http_providers` 60/60, stateless
  49/49, provider media library 165/165, tool loop 16/16, retry 6/6,
  fmt, strict scoped Clippy, feature checks, CLI build, five codecs,
  attachment and structured recovery, both Chrome workflows and PTY
  16/16 passed. Two existing non-durable warnings.

- [x] On `dbc0b2bf`, matching deltas and completed items still
  released Echo despite a contradictory `output_text.done` part.
  Isolated in-band CLI: 22 conflicts in 35 cases sent the synthetic
  read result on a second POST, including both completion kinds,
  invalid slots and a contradiction followed by a match. Check
  supplied text at its original output and part indices, keeping
  one fingerprint per confirmed part. No text reconstruction or
  new ordinary Responses requirements.
  Rechecked `aw --state-backend jsonl --output-print --output-format
  jsonl --tools-mode read-only --tools-allow read`: 35/35. All 22
  conflicts stopped after one POST. Matching, repeated and omitted
  confirmations passed. Echo conflicts kept 7/2 unconfirmed and the
  original accepted context. `cargo test -p aw-cli --test http_providers`
  60/60, stateless 49/49, provider media library 165/165, tool loop
  16/16, retry 6/6, fmt, strict scoped Clippy, feature checks, CLI
  build, five codecs, attachment and structured recovery, both Chrome
  workflows and PTY 16/16 passed. Two existing non-durable warnings.

- [x] Standalone `CompactJournal::check` succeeded but changed
  branches. AW refused before dispatch: no compact POST, meter event,
  receipt or settlement. Restoring the branch did not allow a second
  reservation. No production change. `cargo test -p aw-cli --test
  http_providers` 59/59 and stateless 48/48, fmt and strict HTTP
  Clippy passed. Two existing stateless warnings.

- [x] On `e0ef348d`, matching completed items and identical total
  text hid a changed message boundary. In-band Echo ran; six isolated
  CLI streams sent a synthetic read result on a second POST. Check
  each indexed text span against its terminal message before cutting
  private output. Keep 7/2 tokens unconfirmed on conflict; no tool,
  replay, method switch or change to the accepted context digest.
  Isolated `aw --state-backend jsonl --output-print --output-format
  jsonl --tools-mode read-only --tools-allow read`: 12/12. Indexed,
  unindexed and mixed UTF-8 passed; all nine conflicts stopped after
  one POST. `cargo test -p aw-cli --test http_providers` 59/59,
  stateless 48/48, including reruns with both directions and exact
  replay. Provider media library 164/164, tool loop 16/16, retry 6/6,
  fmt, scoped strict Clippy, feature checks, CLI build, five codecs,
  attachment and structured recovery, both Chrome workflows and
  PTY 16/16 passed. Two existing non-durable warnings.

- [x] Standalone `/responses/compact` with an unsupported output
  item kept 10/3 tokens including four cache reads on the unconfirmed
  report. Matched operation and source. No receipt, settlement,
  redispatch or private content in the report or public history.
  Truncated JSON supplied no counts. Stale authority blocked the
  request. No production change. `cargo test -p aw-cli --test
  http_providers` 58/58, stateless 47/47, provider media library
  164/164, fmt, strict HTTP Clippy, CLI build and five codecs passed.
  Two existing stateless warnings.

- [x] On `e9179e9c`, isolated `aw --state-memory-only --output-print
  --output-format jsonl --provider-profile openai-responses
  --tools-mode read-only --tools-allow read` sent the marker on a
  second POST in eight cases. A delta could complete a truncated
  argument or item confirmation. Later evidence could replace an
  explicit empty final argument string. Echo reproduced the late
  delta with a matching aggregate in ordinary and in-band modes.
  Track confirmation per slot. Reject changes on release; preserve
  repeated identical evidence and other slots still streaming.
  Structured refusal and incomplete still discard calls and keep usage.
  All eight now stop after one POST. Both Echo modes report a
  single unconfirmed attempt and no tool record. All 23 CLI cases
  passed, including omissions, nulls and empty deltas.
  `cargo test -p aw-providers --features prompt-media --lib` 162/162;
  `cargo test -p aw-cli --test http_providers` 52/52, stateless 43/43.
  Tool loop 16/16, provider retry 6/6, fmt, scoped strict Clippy,
  feature checks, full CLI, five codecs, attachment and structured
  recovery, both Chrome workflows and PTY 16/16 passed. Two existing
  minimal warnings.

- [x] On `360c0680`, isolated `aw --state-memory-only --output-print
  --output-format jsonl --provider-profile openai-responses
  --tools-mode read-only --tools-allow read` returned the fixture
  marker on a second POST despite malformed final arguments, a string
  argument index, a string message index or a negative text index.
  All four now stop after one POST. Valid, omitted and null controls
  still complete; an unannounced numeric index still fails (9/9).
  Ordinary and in-band Echo reproduced the malformed message and
  argument cases even with a matching function in the aggregate.
  Both now return one unconfirmed report, no tool record or follow-up.
  Structured refusal and incomplete still keep usage and discard calls.
  `cargo test -p aw-providers --features prompt-media --lib` 156/156;
  `cargo test -p aw-cli --test http_providers` 48/48, stateless
  40/40. Tool loop 16/16, provider retry 6/6, fmt, scoped strict
  Clippy, feature checks, full CLI, five codecs, attachment and
  structured recovery, both Chrome workflows and PTY 16/16 passed.
  Two existing minimal warnings.

- [x] A Responses stream announced a message, completed the same slot
  as a function and repeated it in the final output. With and without
  an in-band window, loopback ran Echo and made a second request.
  Check indexed non-function items before confirming calls in either
  order, even without a final aggregate. Sparse indices remain valid.
  Both loopbacks now fail with one unconfirmed report, no tool record
  and no follow-up. An item-only check still released a call sharing
  an index with text, a refusal or a content part. Include those indices.
  Structured refusals and incomplete answers still discard proposals.
  At 1,024 distinct non-function indices a disjoint call succeeds;
  one more blocks call confirmation, not an ordinary text reply.
  Final provider media 151/151, HTTP 45/45 full and 37/37 stateless,
  fmt, scoped strict Clippy, feature checks, CLI build, five schema
  codecs and structured recovery passed. Two existing minimal warnings.
  Tool loop 16/16, provider retry 6/6, attachment recovery, Chrome
  and PTY 16/16 also passed before adding indexed content checks.

- [x] Pending `recent` followed full SQLite and JSONL `/new`, a sibling
  branch and a saved model change. It was lost on first SQLite binding
  and minimal JSONL same-ID resume. Discard it only after a successful
  target change, independently of Session policy. Keep it on failed
  switches and same-branch checkpoints. Workspace memory `/new` now
  resets both the policy and pending method even before Agent creation.
  Both CLI cuts and RPC, six isolated Session PTY cases, owner 15/15,
  headless 10/10, compaction HTTP 7/7, fmt, strict CLI Clippy, stateless
  check, codecs, cold recovery, Chrome and full PTY 16/16 passed.

- [x] In both full and minimal memory-only CLIs, `/model-policy`
  rebuilt the Agent and left a pending `recent` override that a
  model switch then applied to an unrelated model.
  Both PTYs keep it on the same model and show inherited `off` after
  a switch. Clear the pending name only on a successful model change.
  No transfer of private windows.
  Both CLI builds, stateless check, compaction HTTP 7/7, fmt, strict
  CLI Clippy, codecs, cold recovery, Chrome and full PTY 16/16 passed.

- [x] On `19fbf12b`, loopback replayed the prior encrypted item after
  a branch change. A model excluding tools also received both a call
  and result from standalone output. Now a scope change stops the POST,
  an unreadable journal requires recovery, and tool exclusions block
  application without consuming the paid result. Rechecked a branch
  change during the owner's final check and exact replay with unknown
  model support and no host tools.
- [x] Isolated `cargo test -p aw-agent-core --lib` 150 passed (one
  ignored), `--test journal` 14/14 and `--test provider_retry` 4/4.
  Provider media 128/128, CLI HTTP 27/27, including the seven
  [compaction cases](../../../tests/http_providers/compaction.rs).
  Fmt, scoped strict Clippy (also `-p aw-agent-core --lib`), feature
  cuts (same two minimal warnings), full build, five-codec CLI, recovery,
  Chrome coding, Git Review, cold reopen and PTY 15/15 passed.

- [x] `cargo test -p aw-cli --test http_providers`: 17/17. Independent
  registrations sharing a client, Session isolation, stale/unauthorized
  changes, revocation before dispatch, recent Turns, prefix projection
  and reset. In-band tool follow-up and next Turn; copied context and
  switching away send no private items. Standalone complete window,
  metering, receipt failure and retry without HTTP, stale writer/history/
  journal, interrupted JSON and conflicting stream. Unsettled work
  blocks switching. No private payload in Turn history.
- [x] `cargo test -p aw-cli --lib jsonl_compaction`: 2/2, including
  no summary spend under recent, override retained after checkpoint
  and recovery without a second call. Private XDG/loopback CLI: JSONL
  in-band override, SQLite profile default, missing journal and off ceiling
  refused before dispatch. PTY inspect/set/reset made no model requests.
- [x] `cargo test -p aw-providers --features prompt-media -p aw-agent-core -p aw-inference --lib`:
  providers 103, core 150 (one ignored), inference 55 passed.
  `cargo test -p aw-agent-core --test journal --test provider_retry`:
  14 and 3 passed respectively.
- [x] Repeated full CLI build, provider and CLI Clippy with warnings
  denied, minimal and no-default checks (same two unused functions), Chrome
  coding/approval/reopen workflow with the rebuilt debug executable.
  `cargo fmt --all -- --check` and scoped `git diff --check` passed.
- [ ] Live providers, subscriptions, real invoice reconciliation and
  external certification not run. Public docs and published SDK inspection
  are design inputs only. No workspace-wide or release claim.
