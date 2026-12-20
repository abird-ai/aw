# aw-providers

Optional streaming HTTP providers for [aw-agent-core](../aw-agent-core).
One Agent loop; no automatic provider fallback, model selection, redirects,
proxy environment use or credential sharing. No Rig dependency.

## Choose a provider

```sh
aw --provider-list-profiles                         # offline, including saved profiles
aw model list --provider-profile deepseek           # offline
aw model refresh --provider-profile deepseek        # explicit catalog request
aw --provider-profile deepseek --model-id MODEL --tools-mode read-only "Explain this repository"
```

Set the selected key in the **executor** environment, not on the command line.
For example, `deepseek` uses `DEEPSEEK_API_KEY`. First-run setup and local
browser Settings show the environment variable **name**. The terminal picker
can query the selected catalog. Saving a profile does not call a model.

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
- **ChatGPT subscriptions** use AW's existing full-build OAuth + Responses
  setup, not an API key preset.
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
`openai-text` follows the selected API across ports: text only, no tools or
tool history, no active reasoning or nonzero temperature. It is not a
tool-calling coding route.

See [multi-instance configuration](../../examples/config.toml) and the
[SDK connection API](../../.agents/docs/SDK.md#choose-an-http-adapter).

## Extend a route

- [Preset declarations](src/config/presets.rs) are the single list of fixed
  endpoints, API shapes, key references and wire defaults. Add a compatible
  gateway here, not in each client. `Profile::for_endpoint` selects no key;
  `Preset::profile` includes the recommended reference, never the value.
- `Profile::adapter()` uses the exact API kind and root (ignoring trailing
  slashes). A renamed profile retains the same behavior. A different root
  gets its own match or generic protocol defaults, not the old gateway's
  headers, public catalog path or private continuation rules.
- [Request headers](src/request.rs) are independent of credential custody.
  Discovery uses the same auth contract; public OpenCode listings get no key.
  Go sends a fresh opaque session header, never an AW Session ID.
- [Generation](src/provider/mod.rs) validates options and constructs the
  protocol body. [One decoder](src/provider/stream.rs) per invocation handles
  bounded streams. Incomplete calls and conflicting terminal results fail
  closed. [Live continuations](src/provider/continuation.rs) for Ollama,
  Responses and reasoning Chat APIs stay bound to the destination, model,
  available Turn identity and tool calls. No transcript or diagnostic export.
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

The `anthropic` built-in profile selects `https://api.anthropic.com/v1/messages`, with `ANTHROPIC_API_KEY` as a *reference* read at admitted execution. SSE tool_use blocks, tool_result grouping, native effort and signed thinking continuity are handled by `provider/anthropic.rs`. Continuation is scoped to matching model/endpoint and kept out of durable/public transcripts, not an implicit cross-provider or cross-restart capability. The live `HttpProvider` pins the digest of the selected environment API key; if the key rotates, explicitly create a new provider/Session context. Full builds can select the versioned SecretStore account instead. The first-run wizard offers Claude API (not consumer-subscription sign-in). Other model-specific Anthropic features and manual thinking budgets remain unimplemented; see [accepted history](../../.agents/plans/accepted-history/TODO.md).

## R3b native Gemini GenerateContent (2026-10-09)

The built-in gemini profile uses Google AI Studio GEMINI_API_KEY and the native streamGenerateContent SSE protocol under the configured `/v1beta` API root. The model ID is validated as a single URL segment; x-goog-api-key is the only key transport (no Bearer or query parameter). The same explicit SecretStore custody works in full builds. Provider-specific `gemini.rs` maps tool calls/results, thinking levels where their meanings are known, and preserves exact thoughtSignature-bearing provider parts in transient in-memory context only. Ordinary Session persistence never exports signatures. Model/tool schemas use Google’s documented parametersJsonSchema field instead of silently discarding host-side validation constraints; arbitrary live schema compatibility is still to be tested. Google Interactions and Vertex are separate; ordered media requires the corresponding build feature. Scope: [accepted history](../../.agents/plans/accepted-history/TODO.md).

## R4 shared model metadata catalog (2026-10-09)

aw-providers::catalog is the one source for bounded explicit model discovery, offline reference/configured IDs, optional provider-reported model capabilities/context/output limits, and private per-account 24-hour discovery cache. The default std hosted build uses reqwest and aw-platform private 0600 atomic XDG cache files; neither the no_std embedded kernel nor the primary Agent loop loads this catalog directly. The first-run chooser and aw model CLI consume this source; model discovery never issues account/tool grants or chooses a new payer. Anthropic and Gemini cursors are bounded, cyclic/error pages fail without partial cache commit, and unknown context/prices remain unknown. User-supplied rates are separate exact integer microUSD-per-MTok overrides and cost estimates are not invoices. Bundled reference IDs are dated, informational, and only shown for exact official endpoints. Read [accepted history](../../.agents/plans/accepted-history/TODO.md).

## Source notice

Adapted endpoint and wire conventions from [Rig](https://github.com/0xPlaygrounds/rig/tree/ae83275ae17b7d268bf98d1afce4f212d2af6497/crates/rig-core/src/providers) (MIT).

Copyright (c) 2024, Playgrounds Analytics Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
