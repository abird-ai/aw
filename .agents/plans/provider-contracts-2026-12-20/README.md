# Composable provider contracts

Author: OpenAI
Owner: @pvl

[Status and checks](TODO.md) · [HTTP implementation](../../../crates/aw-providers/README.md) · [HP-9 boundary](../live-programmable-harness-2026-11-28/LEARNING_AND_DELIVERY.md#hp-9--aw-side-inference-and-optional-zerogravity-capabilities)

## Decision

Redesign **resolution and accounting**, not the Agent loop. A preset is a
recipe. A provider is a service or implementation. A protocol is a codec.
A connection is one configured instance. None is a model grant, a payer,
a guarantee about the upstream actually serving an alias, or a price.

Keep `ProviderAccounts` / `ProviderSelection`, exact executor and grant
checks, `TurnJournal`, delivery, SecretStore and original effect admission.
Do not make HTTP, rate data, vendor enums or discovery dependencies of
the kernel. Consumers project the same resolved choice, not independent
guesses from endpoint strings or model names.

### Why break the old shape

- [Presets](../../../crates/aw-providers/src/config/presets.rs) used to
  reconstruct wire behavior solely from API + root. That lost DeepSeek
  behavior on a proxy and turned text-only restrictions into an API kind.
  `Protocol`, `Dialect` and `EndpointPolicy` now separate these decisions.
  `OpenaiText` remains a destination identity, not a separate codec.
- [Discovery](../../../crates/aw-providers/src/discovery.rs) and
  [ModelFacts](../../../crates/aw-agent-core/src/provider/target.rs) answer
  different questions. A catalog observation is not effective admission;
  even a genuine discovery response can refer to another upstream or plan.
- [Usage](../../../crates/aw-agent-core/src/completion.rs) records only
  optional input/output totals. [Pricing](../../../crates/aw-providers/src/catalog.rs)
  quotes ordinary input/output and cache read/write. Neither can identify
  all billable quantities or the actual amount charged for an attempt.

## One resolution path

Target API, **not** a current wire format:

```text
Preset = provider recipe + API selection + starting connection settings + defaults
resolve(connection, exact model/deployment, operation, admitted snapshot?)
    -> immutable offer { codecs, constraints, defaults, sources, rate options }
prepare(offer, explicit request, selected grant, execution limits)
    -> validated invocation or precise refusal
settle(original attempt, provider observations)
    -> usage + reported charges + independently labelled estimate/coverage
```

The [local resolver](../../../crates/aw-providers/src/config/options.rs)
returns a typed HTTP `ModelContract`. [Capabilities](../../../crates/aw-providers/src/config/capabilities.rs)
combine hard ceilings with local declarations. [ModelView](../../../crates/aw-providers/src/catalog.rs)
adds observations and an independent display projection. Neither selects
an upstream variant. [Explicit snapshot admission](../../docs/SDK.md#require-a-model-snapshot)
adds immutable discovery constraints to one live request, not a remote
per-invocation protocol. Model policy still applies first. No cache reads
in the Agent loop, inferred availability, credential inheritance or retry
on stale observations.
Grow it by typed operation families as real codecs land. Avoid both a
single expanding `ProviderKind` match and arbitrary request-body patches.

| Owner | Contributes | Cannot do |
| --- | --- | --- |
| Build + wire codec | Implemented operations, actual encodings, events, validation and hard bounds | Assert a model accepts every encoding |
| Provider recipe | Compatible APIs, dialect, discovery parser, optional typed controls, continuations, metering, dated default prices | Grant a credential, cross-origin request or remote effect |
| Named connection | Endpoint, account reference, API, local constraints, plan and commercial overrides | Inherit another instance's secret, rate or private context |
| Model/deployment and optional serving endpoint | Exact-ID facts, limits, supported combinations, alias or verified pin, tier | Infer immutability or route certainty from a listing |
| Preset and request | Initial choices, then explicit preferences for this operation | Override safety constraints, grants, budget or an unsupported combination |

**Different fields need different rules.**

- Capabilities: independent unknown/yes/no. Intersect hard constraints,
  minimize known limits, preserve explicit denials. A new supported option
  requires an installed implementation. Validate combinations (e.g. tools
  with strict schema), not just individual flags. A known refusal cannot
  become omitted input. No automatic downgrade, model change or retry.
- Defaults: operation request > exact model > connection > preset/recipe.
  Omission, explicit off and provider default are distinct. Keep user
  intent separate from the effective wire value. Reject incompatible
  controls rather than silently pretending a different level was used.
- Authority: independent, live and revalidated. Capability overrides neither
  grant a model nor trigger discovery. A permitted request with no claim
  can retain the existing compatible wire behavior. A strict requirement
  needs positive evidence. No cache read inside Agent admission.
- Discovery: preserve normalized source, scope, observation time, freshness
  and per-field availability. Read bounded adapters only on explicit refresh.
  Make list, detail, endpoint, pricing and account-usage APIs independently
  selectable. No implicit N+1 probes, scraping, cross-service matching,
  redirects, forwarding inference keys to a new origin or probing via chat.
  Require a separate explicit authority for billing/admin credentials.
  Validate the complete snapshot before publication. Reapply local policy
  on read; keep old observations labelled stale after failure.
- Rates: replace a whole card for matching scope unless an explicit typed
  tariff rule specifies inheritance. A missing cache price is not free.
  Dynamic routing may allow a range or no quote, not a fabricated exact rate.
  Never import another provider's price merely because the model ID matches.

### Concrete stress cases

- **ZeroGravity:** portable text/deterministic constraints over Chat. Carry
  these when explicitly selecting that recipe at another port, not by
  recognizing port 8000. A different server at that port stays independent.
  Portable dialect ≠ portable authentication, custom CA, origin-specific
  headers, public catalog URL or private continuation.
- **[DeepSeek thinking](https://api-docs.deepseek.com/guides/thinking_mode/):**
  separate enabled/disabled, native efforts, budgets, mandatory/default
  state, sampling conflicts and private replay requirements. A Chat
  `reasoning_effort` field and tool-round `reasoning_content` alone do not
  implement the documented contract. Bind private context to original
  executor, account, model, dialect and exact history. If required context
  is missing, stop; never reconstruct it from public text.
- **[OpenAI Responses](https://developers.openai.com/api/docs/guides/compaction/):**
  in-band `context_management` with a threshold differs from the separately
  requested `/responses/compact` operation. The latter returns an ordered
  replacement window, not just a summary string. Preserve the entire
  window under compatible private custody, check the original source cut
  and apply by CAS without erasing accepted history. Journal separate paid
  intent before a standalone call; preserve paid but unattached output.
  Do not conflate encrypted items with AW's [local summary path](../../docs/ARCHITECTURE.md#r10-compaction-and-no-dispatch-retry-architecture-2026-10-10).
  Model structured output, service tiers, caching, storage and hosted tools
  as typed options with their own disclosure, effect and cost checks.
- **[Ordered model input and output](MULTIMODAL.md):** one shared content
  view for both directions, including media-only and interleaved results.
  Put protocol-specific checks behind the existing decoder dispatch.
  Chat is a codec, not the SDK content model. Reuse validated prompt parts;
  distinguish delivery, custody, evidence and operation lifecycle.
- **Discovery coverage:** [OpenAI list](https://developers.openai.com/api/reference/resources/models/methods/list)
  gives basic IDs, not a rate card. OpenRouter's published SDK distinguishes
  [model](https://github.com/OpenRouterTeam/typescript-sdk/blob/main/src/models/model.ts),
  [modalities](https://github.com/OpenRouterTeam/typescript-sdk/blob/main/src/models/modelarchitecture.ts),
  [reasoning](https://github.com/OpenRouterTeam/typescript-sdk/blob/main/src/models/modelreasoning.ts),
  [endpoint](https://github.com/OpenRouterTeam/typescript-sdk/blob/main/src/models/publicendpoint.ts)
  and [prices](https://github.com/OpenRouterTeam/typescript-sdk/blob/main/src/models/publicpricing.ts).
  Preserve endpoint variants, nullable efforts, mandatory thinking, per-unit
  tariffs and dynamic prices. `-1` on a router is not a negative or free rate.
  An aggregate model listing does not guarantee the eventual selected endpoint.

## Billing is not price × two counters

Keep three separate facts: rate quote, measured usage and provider-reported
charge. Attribute to original attempt, connection, account, payer, executor,
requested and reported model/serving route, operation and effective tier.
Pin rate source, currency, unit denominator and effective time on admission.
Track priced quantities with checked decimals/integers; round at the specified
billing boundary. Input/output totals can **include** cached, reasoning or audio
tokens. Record inclusion rules before computing disjoint billable quantities.
Do not add nested counters twice.

Support token categories and TTLs, requests, images, audio/video time,
hosted tool units, conditional long-context or time bands and subscription/BYOK
terms when evidenced. Unknown, zero, included, estimated and settled differ.
Show partial coverage. Preserve attempts across retries, failures, children
and compaction. No hard monetary cap without a conservative upper bound.
Never recalculate history with today's catalog or infer payment from cancellation.

### Implemented boundary

- [Executor-local meter](../../docs/SDK.md#meter-http-attempts), opt in
  before dispatch. Original InvocationContext when supplied, configured
  destination fingerprint, model, start time, stream outcome and bounded
  route labels. Keep the report on error. Neither a retry nor the current
  catalog can settle an earlier attempt.
- [Rate selection](../../../crates/aw-providers/src/catalog.rs):
  optional preselected card, verified against the actual destination
  and credential. Evaluate at dispatch. For OpenRouter
  [overrides](https://github.com/OpenRouterTeam/typescript-sdk/blob/main/src/models/pricingoverride.ts),
  apply matching UTC windows in order, then the highest exceeded prompt
  threshold. Refuse unknown conditions, conflicting highest bands or
  discounts rather than assuming base prices.
- [Arithmetic](../../../crates/aw-providers/src/metering/estimate.rs):
  inclusive observations → disjoint lines → checked picoUSD, one
  microUSD display rounding. Preserve real zero and partial coverage.
  Unknown lifetime, cache/media overlap, additional work, nonstandard tier,
  different reported model, BYOK or uncertain completion can preclude a total.
- [OpenRouter usage](https://github.com/OpenRouterTeam/typescript-sdk/blob/main/src/models/chatusage.ts):
  keep `cost` in credits, not upstream cost components. Compare at face
  value only by explicit choice. A host can attach an independently
  established charge to its original local report. No invoice fetch,
  restart reconciliation, account budget or durable record change.

### Scoped model policy

- [Implementation](../../../crates/aw-providers/src/config/policy.rs) and
  [precedence](../../../crates/aw-providers/README.md#layer-model-settings).
  Reuse the Profile contract for local metadata, provider dispatch, catalog
  views and compaction defaults. Exact identity and project matching; no
  implicit workspace file, credential, protocol or grant inheritance.
- Discovery stores source facts, not policy projections. Explicit manual
  catalogs and soft capability corrections can replace upstream defaults.
  Hard limits, exclusions and current adapter support survive every reset.

### Defaults without mandatory policy

- Existing profiles and CLI flags work without a policy file, organization,
  discovery request or new grants. One personal value is one preference.
- Preference order: connection → organization → workspace → project →
  user → personal workspace → personal project → Session → request.
  Within an owner:
  all → API kind → named connection; defaults then exact model at each.
  A preference never selects a new executor, payer or credential.
- Trusted scopes intersect limits and delegated writers independently of
  preference order. Omitted delegation permits ordinary preferences. An
  empty writer set pins a field to its inherited or declared value.
  No child can grant itself authority. Restrictions also cover resets and
  alternative controls for the same setting.
- Retain inactive personal preferences for other scopes. Explain skipped
  values; reject conflicting managed settings and explicit live requests.
  The resolved contract, not separate UI policy, governs dispatch.
- [Request overrides](../../docs/SDK.md#override-one-request) are typed
  generation settings on a single live Turn. Check the exact model and
  request writer before dispatch. Bind private tool continuation to the
  resulting contract. Do not change the selected Profile or reuse prompt
  options for another Turn, summary or auxiliary call. Remote editing and
  persistent formats remain separate contracts.

### Compaction: implemented boundary

- [Agent menu](../../../crates/aw-agent-core/src/compaction/live.rs):
  host-selected defaults, revisioned per-Session overrides on each exact
  provider selection, grants at selection and use. No provider singleton.
  Whole-Turn tail and pinned public projectors alter only model input.
  A JSONL summary still needs independent journal and spending authority.
- [Direct CLI](../../../src/compaction_cli.rs): profile default, startup
  override, interactive inspect/set/reset. A policy rebuild can reapply
  a pending method by name on the same Session, branch, provider and
  model. Never transfer installed menus or private windows.
  Standalone work requires a trusted SDK journal.

- [Native binding](../../../crates/aw-providers/src/provider/compaction.rs)
  on the original selected provider. Hold the exact journal identity weakly.
  No lookup by Session name, no private transcript fields. The Agent's
  borrowed dispatch evidence is not reconstructible from serialized metadata.
- Validate ordered terminal output against completed events and visible
  text. The [OpenAI guide](https://developers.openai.com/api/docs/guides/compaction/)
  distinguishes in-band pruning from exact standalone replacement. Never
  re-execute a call found in retained history. Only a fresh model proposal
  can reach the existing Agent tool policy and journal.
- [Standalone protocol](../../../crates/aw-providers/src/provider/compaction/standalone.rs):
  owner reserves the accepted source and paid operation, revalidates before
  dispatch, settles facts idempotently and fences local application. The
  executor retains private items across settlement failure and stale
  application. Unconfirmed dispatch blocks reuse. Losing the executor is
  not recoverable from a receipt. No production journal or migration implied.

## Compatibility

The [shared Rust migration](../shared-agent-apis/README.md#one-breaking-rust-change)
and [Provider trait change](MULTIMODAL.md#one-provider-invocation) share one
source boundary. [Port callers and adapters](../../docs/SDK.md#port-a-rust-host)
together. Keep existing profile constructors and
accepted TOML as input to one resolver. Do not proliferate kind aliases to
encode options. Keep existing endpoint rates addressable; separate named
prices without copying historic user data. Require an explicit migration
before changing durable identifiers, invocation receipts, SQLite, JSONL
or remote protocols. Disposable discovery observations use a distinct v2
filename; v1 prices and old observations are not overwritten or migrated. New capability or billing records are not
authority to resume, import private state or execute a different target.
