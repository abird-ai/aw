# aw-providers

Optional streaming HTTP providers for [aw-agent-core](../aw-agent-core).
One Agent loop; no automatic provider fallback, model selection, redirects,
proxy environment use or credential sharing. No Rig dependency.

## Embed a provider

Use the [Agent SDK](../../.agents/docs/SDK.md#port-a-rust-host) for one
`ModelCall` and one bounded writer, including through lazy and credential
wrappers. Stock HTTP supports text answers and protocol-specific tool calls.
Media input does not imply media output.

For a [restricted sender](../../.agents/docs/SDK.md#use-a-restricted-sender),
`PreparedRequest` exposes the credential-free body and its single-response
decoder. Select `ResponseEvidence::Protocol` or, for streamed Chat with usage,
`MeteredTokens`. The caller still owns disclosure, dispatch, staging, clean
EOF and settlement. A rejected proposal carries no executable calls.

If you already own request bytes, [bind a response reader](../../.agents/plans/provider-contracts-2026-12-20/RESPONSES.md#restricted-sender-example)
instead. `default-features = false` omits the stock `http` client and
its TLS dependencies. `codec::ResponsePlan::native` uses native evidence;
`codec::chat::Completions::metered` can require indexed calls, joined
argument limits, token ceilings and bounded filtered refusal text. Stage
privately, call `finish_model` at clean EOF, and inspect the per-send
`Observation` even on failure. Check the final consumer feature union.

Metered Chat can [validate usage](../../.agents/docs/SDK.md#use-a-restricted-sender)
without reparsing SSE. `usage_aliases` selects cache hit/miss handling;
`validate_usage` receives typed canonical detail presence, checked totals
and a borrowed normalized breakdown. It can reject, never override checks.

An input error ends the response, including when using the Chat, Responses
or Ollama decoder directly. Discard provisional output and the decoder.
A later completion marker cannot release earlier calls. Gemini accepts
complete function arguments only, not streamed partial proposals.

## Choose a provider

```sh
aw --provider-list-profiles                         # offline, including saved profiles
aw model list --provider-profile deepseek           # offline
aw model refresh --provider-profile deepseek        # explicit catalog request
aw --provider-profile deepseek --model-id MODEL --tools-mode read-only "Explain this repository"
```

Never put the key on the command line. In the full build open
[`/connections`](../../.agents/docs/CLI.md#manage-connections) and press
`A` to add or `E` to edit, or use local web **Settings → Connections**.
Enter a masked API key for the local SecretStore, or specify a variable
**name** in the executor environment (e.g. `DEEPSEEK_API_KEY`).
Testing requests a fresh catalog, not inference. Saving a profile is offline.

| Streaming API | Preset names |
| --- | --- |
| Chat Completions | `openai`, `cohere`, `copilot`, `deepseek`, `doubleword`, `groq`, `huggingface`, `llamacpp` (also `llama`), `minimax-chat`, `minimax-cn-chat`, `mistral`, `moonshot`, `moonshot-cn`, `ollama-chat`, `opencode`, `opencode-go`, `openrouter`, `together`, `venice`, `xai`, `xiaomimimo`, `zai`, `zai-coding` |
| Chat without tool calls | `hyperbolic`, `mira`, `perplexity` — use `--tools-mode off`, without tool history |
| Deterministic text Chat Completions | `zerogravity` — use `--tools-mode off` |
| Responses | `openai-responses`, `copilot-responses`, `opencode-responses`, `opencode-go-responses`, `openrouter-responses`, `xai-responses` |
| Messages | `anthropic`, `minimax`, `minimax-cn`, `moonshot-anthropic`, `moonshot-cn-anthropic`, `ollama-anthropic`, `opencode-anthropic`, `opencode-go-anthropic`, `xiaomimimo-anthropic`, `zai-anthropic` |
| Gemini GenerateContent | `gemini` |
| Ollama NDJSON | `ollama`, `ollama-cloud` |

- **Azure OpenAI** needs a resource origin and a deployment, not a public model
  ID. Use Azure setup or the command below. No automatic deployment discovery.
  Set limits per deployment with `constraints.max_tokens`. For deployments
  that expect `max_completion_tokens`, set `token_field = "max_completion_tokens"`
  on the profile. SDK and CLI overrides still use `max_tokens`.
- **ChatGPT subscriptions** use AW's existing full-build OAuth + Responses
  setup, not an API key preset. AW omits advisory `max_tokens` and
  `temperature` on that route, including saved model preferences.
  Use the connector and host ID together, without an API key reference.
  Required tuning fails before refresh; see [OAuth limits](../../.agents/docs/SDK.md#override-one-request).
- **Copilot** takes an explicitly authorized inference bearer via
  `COPILOT_INFERENCE_TOKEN`. AW identifies itself as AW. No GitHub login,
  editor token exchange or refresh. Service acceptance is unverified.
- Pick the API and region explicitly. Credentials, available models, tool
  support and billing may differ. A compatible protocol isn't a model grant.
  A base URL override or API change clears inherited credential references.
  Changing the server also resets custom CA and non-loopback HTTP permission.
  Re-select a key only after checking the destination.

```sh
aw --provider-kind azure --provider-base-url https://RESOURCE.openai.azure.com \
  --auth-api-key-env AZURE_API_KEY --model-id DEPLOYMENT --output-print "Hello"
```

## Connect local runtimes

A **profile name** selects one connection. A **preset** supplies starting
values. Use a different name for each server or account, even if they offer
the same model. No new adapter or preset is needed for another instance.

| Preset | API root | Kind | Default key reference |
| --- | --- | --- | --- |
| `ollama` | `http://127.0.0.1:11434` | `ollama` | none |
| `ollama-cloud` | `https://ollama.com` | `ollama` | `OLLAMA_API_KEY` |
| `llamacpp` (`llama` uses 127.0.0.1) | `http://localhost:8080/v1` | `openai` | none |
| `zerogravity` | `http://127.0.0.1:8000/v1` | `openai-text` | none |

Use the inference root, not a control UI or the final request path.
Native Ollama uses `/api/tags` and `/api/chat`; the two Chat Completions
routes append `/models` and `/chat/completions`. AW does not start servers
or download models. A loopback address does not guarantee local execution.

```sh
aw model refresh --provider-profile ollama          # request this listener's catalog
aw --provider-profile zerogravity --model-id local --tools-mode off --output-print "Hello"
```

Replace `local` with an ID served by ZeroGravity. For an authenticated listener,
add `--auth-api-key-env ZEROGRAVITY_API_KEY` to the inference command.
`dialect = "deterministic-text"` on Chat (also the existing `openai-text`
identity) follows the recipe across ports: text only, no tools or
tool history, no active reasoning or nonzero temperature. It is not a
tool-calling coding route.

See [multi-instance configuration](../../examples/config.toml) and the
[SDK connection API](../../.agents/docs/SDK.md#choose-an-http-adapter).

## Choose a request dialect

- `kind` selects an API and account family. `Protocol` identifies only
  the wire codec. `Dialect::for_api(kind)` lists compatible recipes.
  Omit `dialect` for the exact preset or API default. Set it explicitly
  to run e.g. standard Chat and DeepSeek behind one proxy.
- Use `Profile::apply_api_overrides` to change destinations. A same-API
  move preserves the wire dialect and connection generation defaults,
  not keys, OAuth, CA, insecure HTTP, the default or additional models,
  or the old profile's per-model rules. Select a model explicitly at
  the new destination.
  An unmanaged `policy.defaults` block carries only generation values
  and resets. With `constraints`, `limits` or `overrides` in that block,
  leave the block behind rather than detach values from their rules.
  This does not change direct profile fields or separately bound
  `model_policy` and Session layers. Recheck restrictions at the new URL.
  Assigning a new URL directly to a mutable config is **not** a safe move.
- [Typed controls](src/config/options.rs): `options` sets a default;
  `model_options."<id>"` replaces the whole set. No arbitrary JSON patches.
  Reject a second thinking control, incompatible dialect, or conflicting
  temperature rather than pretending a request was honored.
- DeepSeek Chat: native `thinking` boolean and optional `low|high|max`
  effort. Omission leaves the provider default (assumed on). The generic
  `instant` shorthand explicitly disables thinking. With thinking and
  tools, require the original live assistant continuations. An older
  assistant message without that private context stops the request; use
  fresh history or choose thinking off explicitly. Never synthesize reasoning.
  With generation overrides or a selected snapshot, check projected input
  before starting the Turn. Device workers check after local reconstruction,
  before reserving a call. Dispatch still verifies the continuation binding.
- OpenRouter Chat: `reasoning.mode` = `enabled`, `disabled`, `effort`
  (value `low|medium|high|xhigh`) or `max_tokens` (positive budget below
  any configured output limit). With [snapshot admission](../../.agents/docs/SDK.md#require-a-model-snapshot),
  the budget must also be below known output and context limits, even
  without `max_tokens`. A declared local context ceiling applies without
  a snapshot. No limit is synthesized. Non-OAuth Responses: `verbosity` =
  `low|medium|high`, independent of the final schema. Wire support is
  not evidence that a particular model accepts a setting.
- Messages: `options = { type = "anthropic", budget_tokens = 2048 }`
  enables manual thinking. Minimum 1,024; strictly below effective
  `max_tokens` (default 4,096). No simultaneous temperature or adaptive
  effort. Messages temperature otherwise ranges from 0 to 1.
- Gemini: `options = { type = "gemini", thinking_budget = 1024 }` for
  exact `gemini-2.5-pro` (128–32,768), `gemini-2.5-flash` (0–24,576)
  or `gemini-2.5-flash-lite` (0 or 512–24,576). All accept -1 for dynamic
  thinking. Zero disables thinking; never substitute a low reasoning level.
  Use budgets **or** effort, not both. Gemini 3 Pro and 3 Pro Preview
  support low/high levels, not medium.
- [Gemini thinking defaults](https://ai.google.dev/gemini-api/docs/thinking):
  `gemini-2.5-pro`, `gemini-2.5-flash`, `gemini-3-pro`, `gemini-3-pro-preview`
  and `gemini-3-flash-preview` default on; `gemini-2.5-flash-lite` defaults
  off. Omission sends no thinking control. A reset restores the default,
  not an off switch. With a thinking denial and a selected default-on
  observation, even Flash-Lite needs `instant` or a zero budget. Neither
  is valid if thinking is mandatory. Temperature remains independent.

### Send inline media to OpenRouter

- Enable `prompt-media`. Both OpenRouter presets send MP4 and WebM
  [video](https://openrouter.ai/docs/guides/overview/multimodal/videos)
  as inline data URLs: Chat uses `video_url.url`, Responses uses
  `input_video` with a string `video_url`. No uploads or external URLs.
- [Audio](https://openrouter.ai/docs/guides/overview/multimodal/audio)
  uses `input_audio` with base64 data and an explicit format. WAV and
  MP3 on both APIs; Ogg, FLAC, audio-only MP4 (`m4a`) and audio-only
  WebM (`webm`) on Chat only. A video track selects the video part instead.
- Choose a model that accepts the original format. No transcoding.
  The dialect selects encoding, not a model, upstream route or price.
  Missing audio or video token
  detail leaves the local estimate incomplete. No media output or
  cross-Turn private context.

### Send images to native Ollama

- With `prompt-media`, send an optional single caption followed by static
  PNG or JPEG images. `prompt-image` alone supports PNG. One user message
  carries the caption in `content` and ordered base64 strings in `images`.
  Text after an image or multiple text parts fail before dispatch.
- Use the [existing part limits](../../.agents/docs/CLI.md#r12--machine-readable-stdout-and-stdio-rpc).
  No local paths, URLs, conversions or automatic model probes. The Cloud
  preset stays text-only. `/api/tags` does not attest to vision support.
- Only the original user message receives the bytes, including live tool
  follow-ups. Private Ollama replay is bound to attachment position and
  content. Later Turns see the ordinary transcript, not image data.

### Select a strict final answer

- A schema alone uses Responses. For a single live HTTP Turn, set
  `RequestOptions.schema_protocol` to the exact adapter and supply
  `TurnOptions.output_schema` separately. No schema text in the prompt,
  automatic negotiation or fallback. The request needs `options`
  permission on the exact model, including for a bare Responses schema
  or a schema attached after snapshot admission.
- Chat (standard or OpenRouter) uses strict `response_format.json_schema`;
  standard Messages uses `output_config.format` alongside any effort.
  Tool follow-ups keep the schema. Only the final answer is validated.
  A refusal cannot turn a partial tool proposal into an executable call.
- Gemini sets `generationConfig.responseMimeType` and `responseJsonSchema`.
  Native Ollama sends the schema in `format`; the Ollama Cloud preset
  declines. Both require tools off and no tool history. The Agent checks
  visible declarations and projected calls and results before starting
  the Turn. Revoking a tool does not erase its history. Chat and Ollama
  need an explicit stop for a validated answer, not just end of stream.
- This selects a wire format, not a model capability or a grant. A selected
  snapshot can narrow support. The endpoint can still reject the request.

## Layer model settings

[One resolver](src/config/policy.rs) for direct HTTP and scoped catalogs.
See [examples/config.toml](../../examples/config.toml) and the
[native SDK](../../.agents/docs/SDK.md#resolve-a-session-model-policy).

**Start with no policy.** An existing profile needs no new keys. One personal
preference can be one line at the top of the TOML file:

```toml
model_policy.user.all.defaults.max_tokens = 2048
```

Add layers only where a choice differs. Later **preferences** win:

1. Provider/connection defaults: the existing profile fields and
   `profiles.NAME.policy`.
2. Shared defaults: `model_policy.organization`, then `organizations.ID`,
   `workspaces.ID`, and `projects."/absolute/path"`.
3. Personal defaults: `user`, then the user's `workspaces.ID`, then the
   user's `projects."/absolute/path"`. At each level a matching
   `users.PRINCIPAL` entry follows the base user entry.
4. Live Session. Clearing it restores the inherited preferences.
5. [One memory-only Turn](../../.agents/docs/SDK.md#override-one-request):
   generation only. Tool follow-ups and safe retries share the same request.

Within each owner: `all` → `kinds.openai` (exact API kind) →
`providers.NAME` (named connection). Within each selector: `defaults` then
`models."exact-id"`. A personal default can override a shared model
preference. IDs and canonical project roots match exactly. No directory
search, project-controlled file or inferred membership.

### Retry before dispatch

```toml
[model_policy.organization]
pre_dispatch_retries = 2
pre_dispatch_delay_ms = 2000

[model_policy.workspaces.lab]
max_pre_dispatch_retries = 1

[model_policy.users.alice.workspaces.lab]
pre_dispatch_retries = 0
```

Use these at the scope level, not inside model defaults. Omit to inherit.
The last matching preference wins; every matching ceiling binds. Both are
0–2 extra attempts per model round. Here Alice opts out in lab; other lab
users inherit one unless they set a lower value. Explicit CLI requests above
the ceiling fail instead of silently clamping. `FileConfig::retry_settings`
returns the effective policy and sources. The first delay resolves separately
(0–60000 ms, default 2000); the second doubles up to 60000 ms. Both share
the original deadline and can be cancelled. Zero delay means immediate,
not disabled.

The stock HTTP adapter recognizes a refused connection **before** request
dispatch, except for a private Responses round already marked unconfirmed.
Transport retries and redirects are off. A timeout, HTTP response or partial
output never proves non-dispatch. For separately authorized durable retries,
a 429 needs a recognized rate-limit code and a valid `Retry-After`. An
ambiguous 429, exhausted quota or payment failure does not trigger a probe.
The parser reads at most 16 KiB of error data within 500 ms and keeps no
response text.

### Scheduled opening-step retry preferences

```toml
[model_policy.organization.scheduled_retry]
initial_ms = 2000
maximum_ms = 60000
periodic_ms = 1800000

[model_policy.workspaces.lab.scheduled_retry_limits]
max_attempts = 8
restart = "resume-safe"

[model_policy.users.alice.workspaces.lab.scheduled_retry]
autonomous = true
restart = "retry-last"
max_attempts = 10
```

`FileConfig::scheduled_retry_settings()` resolves data for a separate,
accounted attempt at the opening model step. Alice requests autonomous
scheduling in lab with **eight total attempts**, including the first.
Other users remain interactive. This is independent of in-Turn retries.
Resolving settings does not schedule or dispatch work, enable startup
recovery, or authorize retrying an unknown outcome.

- At the same scopes as pre-dispatch retries, omit to inherit. The last
  preference wins per field. `scheduled_retry_limits` takes the same keys;
  every matching ceiling binds (smallest number, `false` beats `true`).
  A ceiling cannot opt in. `ScheduledRetrySettings.limits` exposes these
  ceilings separately from preferences and defaults. Use the current
  attempt, elapsed and autonomy limits when admitting existing retries;
  keep the original backoff and absolute due time.
- `scheduled_retry.restart` defaults to `ask`. From tightest to loosest:
  `off` < `ask` < `resume-safe` < `retry-last`. Here the lab ceiling caps
  Alice's preference at `resume-safe`. Only `scheduled_retry_limits.restart`
  can further restrict an existing operation's frozen restart preference.
- `off`, `ask` and `resume-safe` never authorize an automatic model repeat.
  `retry-last` can permit a separately armed startup attempt only for a
  supported opening step with frozen `Autonomous` mode, affirmative consent
  and exact evidence of non-dispatch. It does not guarantee dispatch.
  No restart setting changes autonomy or due time, or implies automatic
  result reattachment.
- [Armed startup](../../.agents/docs/CLI.md#try-one-due-retry-at-startup)
  uses the credential-free native Ollama adapter or the stock llama.cpp
  Chat Completions endpoints (`llama`, `llamacpp`). Matching an account
  name isn't sufficient. The adapter projects the exact POST without
  opening a connection. No old request gains evidence on upgrade.
- Defaults: `autonomous = false` (interactive), `max_attempts = 16` (1–16),
  `initial_ms = 1000`, `maximum_ms = 60000`, no periodic interval.
- `max_elapsed_ms` (1–9,223,372,036,854,775) bounds the wait from the
  original operation's creation to **any** retry. It never times out work
  already in flight. There is no elapsed limit by default, but a matching
  `scheduled_retry_limits.max_elapsed_ms` applies even without a preference.
- Exponential waits double up to `maximum_ms`. An optional `periodic_ms`
  selects the interval after the first capped wait; `0` clears that
  interval, not the retry preference. Require
  `1 ≤ initial_ms ≤ maximum_ms ≤ 86400000` and any positive
  periodic interval between `maximum_ms` and 86400000. Incompatible
  inherited bounds fail resolution. Server not-before times still apply.

### Manage only the settings that need it

```toml
[model_policy.organization.all.defaults]
max_tokens = 4096
constraints.max_tokens = 16384

[model_policy.workspaces.lab.providers.work.defaults]
max_tokens = 2048
constraints.max_tokens = 8192
overrides.max_tokens = ["user", "session"]
temperature = 0.3
overrides.temperature = []

[model_policy.user.workspaces.lab.providers.work.defaults]
max_tokens = 6144
```

Here `work` in `lab` uses 6,144 tokens. A Session can request 7,000 but not
9,000, and cannot change the temperature. The workspace does not edit the
user's settings elsewhere.

- Omitted `overrides` imposes no additional restriction. A list permits
  only the named **downstream** writers: `workspace`, `project`, `user`
  (including personal subscopes), `session`, `request`. Lists intersect; `[]` locks the
  field. Set the value alongside the lock to enforce a specific value.
  Shared owners can restrict, not restore, a parent's denied permission.
- Keys: `max_tokens`, `temperature`, `reasoning`, `options`, `capabilities`,
  `compaction`; also `default_model` and `catalog` at the connection-wide
  `defaults` level. Native reasoning options require both option and
  reasoning permission. Restrict actual model use with `include`/`exclude`,
  not a lock on the startup preference.
- Shared `constraints.max_tokens` sets an output ceiling. Without a
  preference, including after a reset alone, send the ceiling or a
  lower adapter default. At an 8,192 ceiling standard Chat sends
  8,192 and Messages sends 4,096. An explicit Messages request can
  exceed that default, not the ceiling.
  `constraints.temperature = [0.0, 1.0]` requires an in-range value.
  Bounds intersect. A saved personal preference outside the bounds or
  delegation is inactive in that scope, not deleted. This includes a
  personal Messages or OpenRouter reasoning budget at or above a shared
  `constraints.max_tokens` ceiling. A lower output **preference** does not
  deactivate reasoning: incompatible settings still fail. Explicit conflicting
  Session and request edits fail. Inspect `explain_model`, `explain_request`
  or `aw model show`. In the example the list allows Session edits to
  `max_tokens` but **not** per-request edits.
- For an accepted field, `reset` clears preferences **before** applying
  values. An inactive personal `max_tokens` replacement also skips
  its reset in the same patch. A reset alone clears the preference,
  not the shared ceiling. Choose `capabilities`, `temperature`,
  `max_tokens`, `reasoning`, `options`,
  `compaction` or `all`. Reset requires the same permission as writing.
  Under a temperature bound, deterministic Chat resets to zero if
  permitted and in range. Ordinary Chat needs an explicit replacement.
  Native option sets replace as a unit. Unsupported combinations fail.

### Discovery and hard limits

- `capabilities` inside a policy corrects model observations field by field.
  `limits`, the original connection/model constraints and adapter limits
  always apply last. A reset cannot erase these ceilings.
- `include` intersects and `exclude` accumulates exact IDs across scopes,
  for both listings and generation. No pattern expansion. A listing does not
  add an account grant. `default_model` picks only an already configured ID
  on fresh activation, never a new destination or payer.
- Discovery modes, most restrictive wins: `online` allows explicit requests,
  `cached` forbids network access, `manual` uses configured IDs only.
  `catalog` replaces the entire candidate list, even when empty, and implies
  manual mode. It is not an execution filter; use `include` for that.
  No policy supplies a credential or endpoint. Azure deployments are manual;
  generic discovery does not access OAuth credentials.
- Filters run on the local view, not the upstream request. A refresh stores
  the complete validated observation under its original account scope.
  A fresh empty match is not a cache miss. Generation defaults to local
  settings; dispatch never reads a mutable discovery cache.

## Resolve model capabilities and rates

- [TOML examples](../../examples/config.toml): optional `capabilities` for
  the connection and `model_capabilities."<exact model>"` for a model.
  Declare `tools`, `thinking`, `image_input`, `audio_input`, `video_input`
  and `context_tokens` independently. Omitted means unknown. False wins;
  the smallest known context limit bounds the effective `max_tokens`,
  including inherited and adapter defaults. An excessive maximum fails
  generation rather than being clamped. This does not measure the prompt
  or guarantee it fits. Declarations never add entries to `model` or `models`.
- `Profile::resolve_capabilities(model)` applies local declarations under
  the compiled encoder/API ceilings. `ProviderSelection::supports_tools()?`
  checks the current grant and selected model. Unknown retains existing
  wire behavior. Media still needs a compatible MIME/size/combination.
  `thinking=false` rejects known active modes, including the DeepSeek
  default. It is not a guarantee about unknown server defaults. Local
  aliases are not immutable inference pins.
- `aw model refresh` stores observations, not local constraints.
  `aw model show` separates source metadata, the local request contract,
  projected limits and the effective token rate. Inspecting one ID does
  not resolve settings for unrelated entries or change a running Agent.
  OpenRouter's two fixed roots/API pairs can report modalities,
  parameters, reasoning defaults and efforts. Only
  `aw model endpoints AUTHOR/MODEL --provider-profile openrouter` requests
  serving variants. One public read, no key, probing or route selection.
- On refresh, identical observations for an ID collapse across pages.
  Conflicting rows, malformed token limits or invalid parameter lists
  fail before replacing the cache, even for IDs hidden by local filters.
  When present and non-null, `top_provider` and OpenRouter `architecture`
  must be objects. The same rule applies to `capabilities` and its
  nested `supports` (compatible Chat and Responses) or `thinking`
  (Messages).
  Native compatible `reasoning` accepts booleans or opaque objects;
  only OpenRouter interprets a reasoning descriptor. Messages
  `lifecycle` accepts `active`, `deprecated` or `retired`. Missing and
  null values remain unknown.
  A mistyped Gemini `nextPageToken` or Anthropic `has_more` fails
  refresh rather than ending it early.
  Within one row the tighter output ceiling and any explicit tool denial
  win. Null limits remain unknown.
- Generation preflight checks the same path segments as URL construction.
  Gemini accepts one ID (up to 128 bytes) with an optional `models/`
  prefix. Azure requires one deployment name (up to 64 bytes). Policy
  and grants use the original ID, not the URL segment. These path rules
  also filter configured and cached candidates without rewriting the
  snapshot. They do not apply to OpenRouter's `author/model` IDs.
- Gemini discovery accepts one ID after `models/`. If supplied,
  `supportedGenerationMethods` must be a string list. A list without
  `generateContent` excludes that ID. If another row would include the
  same ID, refresh fails in either page order. An omitted list alone
  remains unknown.
- [Require a fresh observation](../../.agents/docs/SDK.md#require-a-model-snapshot)
  for one memory-only Turn with `Cache::admit_request`. This opt-in check
  intersects the local contract with the exact cached model. A local
  correction in the display projection cannot erase a discovery refusal.
  Missing facts remain unknown. Refresh separately; no automatic fallback.
  An explicit tool refusal excludes both declarations and prior
  calls or results, even without live tools. Media checks also use
  the effective request. An override does not change the profile's
  defaults or the next Turn.
  A supplied effort list constrains only transmitted levels, including
  DeepSeek shorthand. Messages and DeepSeek off send a switch. Native
  Ollama sends a boolean. Deterministic Chat sends temperature zero
  without an effort. A deterministic request cannot switch off default
  reasoning, so a selected model with reasoning on by default is refused.
- OpenRouter `supported_parameters` is a list of normalized controls. If
  present, check `max_tokens` (also Responses `max_output_tokens`),
  `temperature`, `verbosity`, tools and reasoning. An effort listing
  alone does not imply support for a token budget. A specific reasoning
  descriptor can cover the named effort or budget. Chat `disabled` and
  Responses `instant` send the literal effort `"none"`. A supplied effort
  list must contain that string, not just JSON null. Mandatory reasoning
  still forbids switching off. Strict answer schemas require
  `structured_outputs`, not just `response_format`.
- Outside OpenRouter, native OpenAI-compatible Chat and Responses
  `/models` discovery retains an explicitly empty parameter list. Nonempty
  native lists and lists from shared public catalogs supply tool evidence
  only. Refresh explicitly to update earlier observations.
- `ModelFacets::supported_parameters` supplied through SDK `Cache::store`
  lists normalized controls on any route. For example, `["tools"]` on
  Chat rules out a token cap, unlike the same names in a native response.
- An absent list imposes no additional restriction. An empty list excludes
  standalone DeepSeek switches, including `instant`, not omission.
  An advertised effort can still authorize its accompanying switch.
  If supplied through the SDK, an empty list excludes Gemini thinking
  budgets (not inferred defaults) and **all** native Ollama requests:
  even its default sends `think: false`.
- [Tariffs](src/catalog/facets.rs) retain per-unit decimal USD or dynamic
  pricing. The simple token projection omits conditional prices, discounts
  and nonzero request fees. A separate five-minute cache-write rate
  leaves the simple write rate unknown: the simple estimator cannot
  split out those tokens. Input, output and read rates remain available.
  Use `Cache::quote` for the whole selected card.
  Apply matching time windows in order, then only the highest exceeded
  prompt threshold. Tied rates must cover the same units. Exact picoUSD
  amounts agree across decimal spellings (`3e-6` and `0.000003`); a
  one-picoUSD difference blocks the total. Lower bands do not stack.
  A typed `RateRule` overrides only its listed units. An empty winning
  band leaves the time-adjusted rates intact. OpenRouter discovery
  does not infer such a rule: an override without a recognized price
  leaves the conditional tariff unresolved. An explicit zero is a price.
  A timed prompt band needs UTC only if it can win or tie. A known
  time outside the window excludes the band even without a prompt
  count. Quote freshness still requires the request time.
- `aw model price set` and `remove` default to the named connection.
  Use `--model-price-scope endpoint` for the previous shared layer.
  One complete named card overrides a shared card, which overrides
  reported prices. Missing units stay unknown. No actual billing claim.

## Meter one HTTP attempt

- [Rust example](../../.agents/docs/SDK.md#meter-http-attempts):
  opt into `with_meter` on either HTTP provider. The existing decoder
  collects cumulative observations. A lost stream can still have usage
  and a reported charge. Neither a terminal event nor a retry settles it.
  A corrupt UTF-8 line or an overrun of the 32 MiB stream limit
  does not erase earlier complete events in the same chunk. Keep
  their partial text, counts and reported charge. Only in-budget
  bytes reach the decoder. Neither error permits confirmation or
  tool release.
- [Breakdown](src/metering/observation.rs) uses **inclusive** totals.
  Anthropic's separate cache counters join ordinary input; Gemini thoughts
  join candidate output. Each cumulative component replaces its previous
  value, including zero. A partial frame does not clear omitted components.
  Without an ordinary input or candidate count the respective total stays
  unknown. Chat and Responses details already sit inside totals.
  With or without a meter, their replies retain the latest reported
  input and output counts even if the terminal event omits them.
  These counts are not independently verified.
  Cache hits and misses must fit the prompt. A later correction cannot
  erase a same-frame overrun. Messages cache reads and writes must
  fit together even if ordinary input is absent. Write lifetimes are
  subsets of writes. Cache and media can overlap; do not sum them as
  disjoint subsets.
- A valid Ollama `done:true` envelope supplies counts even when its
  message is rejected. Malformed non-null counts mark usage invalid.
  Ordinary Messages requests retain reported usage on `refusal` and
  `model_context_window_exceeded` without accepting either stop.
  A recognized stop can also report usage when a content block
  remains open. The block error still rejects the reply and its
  tool calls. A rejected reply can yield a subtotal, not a total.
- If Messages input or Gemini output overflows, decoding still fails.
  The unconfirmed report keeps independent counts, clears the failed
  sum and marks `invalid_usage`. `Attempt::estimate()` returns no
  subtotal. When a Messages delta omits output, a rejected delta
  preserves the last observation. An accepted delta leaves the final
  output count unknown.
- A cache-write lifetime does not establish the total writes. Without
  that count, keep independently priced lifetimes and output, not a
  guessed ordinary input line. Check `MissingDetail(CacheWriteToken)`.
  In Messages, cache writes are **additional** to ordinary input.
  Positive lifetime counts without a write total leave inclusive input
  unknown, even without a meter. A later aggregate resolves the split.
  Zero corrects only the lifetime it names. If a write rate or
  lifetime detail requires a missing write total, omit input audio,
  video and image tokens that could be writes. Keep independently
  priced reads and flat fees. Writes must fit within reported misses
  and cannot overlap cached audio.
- Chat, Responses and Gemini check each frame for contradictions, then
  reconcile the latest counts when delivering the attempt, even after
  stream loss. A total bounds the missing prompt or output count after
  subtracting disjoint work, but never supplies it. A complete hit/miss
  split must agree with an exact remainder. Even when both prompt
  and overall counts are missing, hits plus misses bound the combined
  audio, image and video input tokens. They do not supply a billable
  prompt count.
  A Gemini `totalTokenCount` can precede the final candidate, thought
  or tool count. After stream loss, check bounds and complete splits;
  omitted thoughts or tool work need not be zero. Even unpriced
  modalities must fit. Tool prompt tokens can explain part of that
  total but remain `AdditionalWork`, not ordinary input or output.
  Neither totals nor cache misses are extra billable units.
- Nonempty Chat `reasoning_content` or Gemini `thought: true` text
  shows reasoning, not its token count. On Chat, a missing split
  leaves positive output unpriced. This includes a single valid
  reasoning delta alongside a provider error: the meter retains the
  reported counts but the decoder rejects the frame. No reasoning
  is inferred from the error body. Gemini thoughts are additional:
  `Attempt::estimate()` keeps the independent candidate line. With
  thought text but no `thoughtsTokenCount`, it withholds the total even
  for zero candidate tokens. Both gaps are `MissingDetail(ReasoningToken)`.
  A reported count, including zero, wins. Requested effort and
  signatures alone do not show usage. The meter retains only a
  nonserialized presence flag, not the content or its length.
- Gemini tool prompt details can prove extra work without a scalar count.
  A later zero can clear a known modality's `AdditionalWork`, not an
  earlier contradiction. Unknown labels are not retained, so a zero
  for one cannot cancel earlier unrecognized work.
  Messages `server_tool_use` and OpenAI-compatible
  `server_tool_use_details` must be objects when non-null. Malformed
  containers invalidate estimates, not the answer. Missing or null
  counts preserve earlier searches; explicit zero replaces them.
  OpenRouter compares executed calls with reported web searches at
  delivery. Requested calls are not executions. Excess executions or
  non-null `deferred_tools_details` or `cost_details.server_tool_cost`
  prevent a full estimate. Even empty details or a zero fee do not
  establish the quantity. Only `usage.cost` reports credits.
- Ollama checks route labels on every accepted frame. Conflicting model
  names prevent a full estimate, even if the final frame reports only
  counts. The answer and measured quantities remain available.
- If misses are fewer than prompt tokens or Gemini reports any positive
  cached modality, a missing read count leaves ordinary input unknown.
  Even a text-only card reports `MissingDetail(CacheReadToken)`.
  In a live attempt, cached image or video detail can also rule out
  pricing the overlapping tokens. A later zero clears evidence for
  that known modality, not its siblings. A detail does not supply the
  total reads, nor does a later total supply a missing rate.
- If a tariff prices cache reads or cached audio, a missing read
  count and missing cached-audio split leave the uncached audio
  quantity unknown. Zero reads or misses covering the whole prompt
  rule out overlap. Misses do not supply a missing read count.
  When cached text accounts for every read, none can overlap audio,
  image or video tokens. Cached text and separately counted cached
  audio can also exhaust the reads, leaving no visual overlap.
  This does not supply missing token counts or rule out cache writes.
  An unknown intersection is ambiguous, not itself a contradiction.
  Check reads plus known uncached tokens against
  the prompt, including Gemini's text and audio details. Known
  uncached tokens also have to fit in reported misses even when
  the read count is missing. Do not add overlapping cache writes.
- If a dispatched image, audio or video part lacks an input token count,
  the ordinary remainder is unknown. A per-image rate can price the
  dispatched image count even when the cache overlap is unknown.
  Competing per-image and per-image-token charges or inconsistent
  counters rule out that line. Check `MissingDetail` and
  `AmbiguousOverlap`. Explicit zero differs from a missing count;
  other priced lines are not a total.
- For live billing diagnostics use `Attempt::estimate()`, not just the
  raw counters. Gemini can report a partial breakdown before or after
  its parent count. Each known modality updates independently. Duplicates
  within a list and counts above their parents are invalid. Even for
  unknown labels, a cached count must fit its matching prompt count
  in the same frame. Keep only numeric bounds for late totals. Never
  match unknown labels across frames.
  Thoughts cannot cover excess candidate tokens. Inconsistent usage
  blocks arithmetic without discarding the reply or an independent charge.
- [Estimator](src/metering/estimate.rs): disjoint lines, checked trillionths
  of USD, round the sum once for microUSD display. Price requests, tokens,
  input images and searches only with compatible evidence. Inspect gaps:
  a subtotal is not a total or a lower bound. Dynamic rates, stale discovery,
  unresolved conditions, discounts and ambiguous overlaps can prevent a quote.
- OpenRouter `usage.cost` is in credits. Do not add upstream cost components,
  equate credits to paid USD by default or infer the invoice from a catalog.
  [CLI estimates](../../.agents/docs/CLI.md#r4-shared-providermodel-catalog-2026-10-09)
  use supplied counts, not recorded Sessions or an account API.

## Responses compaction

[Install methods](../../.agents/docs/SDK.md#choose-compaction-for-a-live-session)
on the live Agent, not the shared HTTP provider. A profile can set
`compaction = { method = "recent", keep_recent = 8 }` independently of the
wire protocol. [Private Responses methods](../../.agents/docs/SDK.md#compact-a-live-responses-session)
are selected through the same menu, one at a time. Each window belongs to
the exact Session, branch, provider selection and journal. Recheck live
scope before replay and dispatch. Switching away from an idle window
releases it; no carryover to another method or Session.

- In-band: send `context_management` with a positive `compact_threshold`
  on ordinary streamed `/responses` requests with `store:false`. Check
  completed items against the stream, then keep the latest encrypted
  compaction item and all following output in order. No extra request.
  For private replay, each indexed text delta must fit its terminal
  assistant message. Matching the combined text is not enough across
  a cut. Unindexed text still counts toward the combined answer.
  Optional `response.output_text.done` and `response.content_part.done`
  events with both indices and non-null output text must agree with
  the exact terminal part and each other. Without a part index,
  nonempty text with an output index still identifies an assistant
  message. Neither event supplies visible deltas.
- Standalone: after a committed Turn and separate paid intent, POST
  `/responses/compact` at the **same** destination. Send the current
  input array and instructions, not a new prompt or executable tools.
  Use the **entire** returned window, including retained items on either
  side of compaction. Apply explicitly. If the model excludes tools,
  a retained function call or result prevents application. Keep the
  paid result and receipt; never prune or redispatch it.
- Supported: scoped Chat Turns on non-OAuth encrypted Responses, a stable
  initial instruction prefix, text and native function calls/results.
  The compacted array stays in memory (2 MiB bound); unsupported items,
  conflicting output or changed history stop reuse. Ordinary message,
  stream and tool limits still apply. No media, strict schema, hosted
  tools, configuration updates, explicit triggers or server-stored chains.
- [Wire contract](https://developers.openai.com/api/docs/guides/compaction/)
  · [Loopback Agent tests](../../tests/http_providers/compaction.rs).
  No provider compatibility or durable recovery guarantee.

## Extend a route

- [Preset declarations](src/config/presets.rs) are the single list of fixed
  endpoints, API shapes, key references and wire defaults. Add a compatible
  gateway here, not in each client. `Profile::for_endpoint` selects no key;
  `Preset::profile` includes the recommended reference, never the value.
- `Profile::adapter()` resolves endpoint policy by exact API kind and root
  (ignoring trailing slashes). Only that policy selects extra headers,
  authentication scheme and catalog paths. The request dialect cannot
  carry them or a private continuation across origins.
- [Request headers](src/request.rs) are independent of credential custody.
  Discovery uses the same auth contract; public OpenCode listings get no key.
  Go sends a fresh opaque session header, never an AW Session ID.
- [Generation](src/provider/mod.rs) validates options and constructs the
  protocol body. [One decoder](src/provider/stream.rs) per invocation handles
  bounded streams. Incomplete calls and conflicting terminal results fail
  closed. A Responses function call cannot share its output index with
  a non-function item, text, refusal or content part. Repeating the
  function in the final output does not resolve a conflict. To confirm
  calls, track up to `MAX_MESSAGES` distinct non-function indices.
  Indices may be sparse; unindexed text does not claim a slot.
  Malformed non-null indices on those events or
  `response.function_call_arguments.done` prevent call release.
  The latter's non-null `arguments` must be a string. A completed
  function item or indexed argument string confirms that slot: later
  deltas cannot add bytes. An empty string on `.added` can be a
  placeholder, not on `.done`. Matching argument confirmations can
  repeat. They remain optional for an otherwise complete call.
- Chat and Gemini accept a single candidate. A supplied index must
  be the integer zero, including on later fragments. Chat and native
  Ollama accept only `function` tool calls. Missing or null candidate
  indices and call types are allowed. A Chat tool fragment still needs
  its own numeric call index. Gemini's supplied content role must be
  `model`. An invalid call ID cannot trigger legacy ID generation.
- Messages needs an actual argument object before releasing a
  `tool_use` block. An explicit `input: {}` is valid. If `input` is
  missing, the JSON deltas must supply a complete object. Nonempty
  initial input must agree with any streamed replacement.
- Gemini requires a settled finish reason and a complete SSE stream.
  Non-null `finishReason` and `promptFeedback.blockReason` must be
  strings, including on intermediate events and bookkeeping trailers.
  Omitted, null and unspecified reasons do not settle a candidate.
  A trailing `data:` line without its blank separator leaves the
  attempt unconfirmed, even after `STOP`. Do not treat HTTP EOF as
  a separator. Complete usage events and comments are allowed.
- Native Ollama requires one `done:true` record and a complete HTTP
  body before releasing tool calls. Blank lines and a missing final
  newline are fine. Later records, transport loss or an idle timeout
  leave the attempt unconfirmed. HTTP keep-alive does not need to end.
  Chat and Ollama treat a malformed non-null finish reason as `other`,
  never as an implicit stop. SSE completion markers are unchanged.
- [Live continuations](src/provider/continuation.rs) for Ollama,
  Responses and reasoning Chat APIs stay bound to the destination, model,
  dialect, controls, available Turn identity, public prefix and tool calls.
  Messages and Gemini use this binding for generation overrides or input
  parts. A follow-up must keep the original attachments in order, not
  just the same MIME labels. Gemini signatures stay with the exact
  model ID even when the bare and `models/` forms use the same URL.
  No transcript or diagnostic export.
- A genuinely different backend can implement the SDK's
  [Provider trait](../../.agents/docs/SDK.md#identity-aware-provider-invocation)
  without the HTTP crate. See [CLI](../../.agents/docs/CLI.md#choose-a-provider)
  and [build status](../../.agents/docs/BUILD-STATUS.md).

Scope: streaming coding inference for the 25 OpenAI-family, eight Messages
and one Gemini selections in [Rig's registry](https://github.com/0xPlaygrounds/rig/tree/ae83275ae17b7d268bf98d1afce4f212d2af6497/crates/rig-core/src/providers/registry.rs).
This is not live certification, general Rig API parity or porting embeddings,
reranking, image generation or realtime APIs. Rig lists Bedrock, Vertex AI,
Gemini gRPC, Candle and Voyage AI as catalog-only, not selectable chat
transports. They are not AW presets.

## R3a native Anthropic Messages (2026-10-09)

The `anthropic` built-in profile selects `https://api.anthropic.com/v1/messages`, with `ANTHROPIC_API_KEY` as a *reference* read at admitted execution. SSE tool_use blocks, tool_result grouping, native effort and signed thinking continuity are handled by `provider/anthropic.rs`. Continuation is scoped to matching model/endpoint and kept out of durable/public transcripts, not an implicit cross-provider or cross-restart capability. The live `HttpProvider` pins the digest of the selected environment API key; if the key rotates, explicitly create a new provider/Session context. Full builds can select the versioned SecretStore account instead. The first-run wizard offers Claude API (not consumer-subscription sign-in). For manual thinking budgets see [typed options](#choose-a-request-dialect). For the original adapter scope, see [accepted history](../../.agents/archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md).

## R3b native Gemini GenerateContent (2026-10-09)

The built-in gemini profile uses Google AI Studio GEMINI_API_KEY and the native streamGenerateContent SSE protocol under the configured `/v1beta` API root. The model ID is validated as a single URL segment; x-goog-api-key is the only key transport (no Bearer or query parameter). The same explicit SecretStore custody works in full builds. Provider-specific `gemini.rs` maps tool calls/results, thinking levels where their meanings are known, and preserves exact thoughtSignature-bearing provider parts in transient in-memory context only. Ordinary Session persistence never exports signatures. Model/tool schemas use Google’s documented parametersJsonSchema field instead of silently discarding host-side validation constraints; arbitrary live schema compatibility is still to be tested. Google Interactions and Vertex are separate; ordered media requires the corresponding build feature. Scope: [accepted history](../../.agents/archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md).

## R4 shared model metadata catalog (2026-10-09)

aw-providers::catalog is the one source for bounded explicit model discovery, offline reference/configured IDs, optional provider-reported model capabilities/context/output limits, and private per-account 24-hour discovery cache. The default std hosted build uses reqwest and aw-platform private 0600 atomic XDG cache files; neither the no_std embedded kernel nor the primary Agent loop loads this catalog directly. The first-run chooser and aw model CLI consume this source; model discovery never issues account/tool grants or chooses a new payer. Anthropic and Gemini cursors are bounded, cyclic/error pages fail without partial cache commit, and unknown context/prices remain unknown. User-supplied rates are separate exact integer microUSD-per-MTok overrides and cost estimates are not invoices. Bundled reference IDs are dated, informational, and only shown for exact official endpoints. Read [accepted history](../../.agents/archive/2026-q4/plans/phases-0-68-source-checkpoint-2026-10-18.md).

## Source notice

Adapted endpoint and wire conventions from [Rig](https://github.com/0xPlaygrounds/rig/tree/ae83275ae17b7d268bf98d1afce4f212d2af6497/crates/rig-core/src/providers) (MIT).

Copyright (c) 2024, Playgrounds Analytics Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
