# aw-agent-core

Headless Rust Agent, conversation and extension contracts. No HTTP client,
terminal, web server or database required. Supplied as workspace source,
not a stable ABI. See the [SDK](../../.agents/docs/SDK.md), [host migration](../../.agents/docs/SDK.md#port-a-rust-host)
and [build status](../../.agents/docs/BUILD-STATUS.md).

- Use `Agent::prompt` for text or `Agent::generate` for selected providers,
  settings, schemas and [ordered input and output](../../.agents/docs/SDK.md#submit-ordered-text-and-media-in-rust).
  A trusted host supplies provenance through `generate_from`. A returned
  Turn can fail. Only `Turn::answer()` exposes accepted final parts.
  Persist `Turn::into_record()`, not the live answer. [Direct and typed
  examples](tests/authoring.rs) use the ordinary provider and Tool paths.
- [Offer a specialist](../../.agents/docs/SDK.md#offer-a-specialist) with
  `agent.as_tool(name, description)?`. Grant Process separately. Inspect
  `turn.delegations()` for nested attempts, not the parent answer.
- Bind a managed Agent with `controller.attach(agent, journal, verify_input)`.
  Drive one eligible Input with `session.turn(&selection).run_next().await`.
  Recovery requires the [same enrolled journal](src/journal/exchange.rs).
- Observe the bound Session with `session.watch()?`. Optional `realtime`
  supports [finite timed takes](../../.agents/docs/SDK.md#submit-a-timed-demonstration)
  on a consenting in-memory owner and provider. No device or transport
  is enabled by the feature.
- Implement [Provider](src/provider.rs) with one `invoke`. Preflight sees
  descriptors, not the prompt. Forward the original `ModelCall` through setup.
  Write provisional content to `ModelOutput`; return a typed finish and usage,
  not a second answer. [Local example](../../examples/sdk-host/src/fixture.rs).
- Use [RoundPolicy](src/agent/round.rs) for a smaller offer and whole-group
  admission. It cannot grant execution. Native reviewed tools pair approval
  and dispatch. [Extension example](../../examples/rust-extension/src/lib.rs).
- Use [TurnJournal](src/journal.rs) to record intent before effects, preserve
  ordered receipts and settle the Turn. Context preparation does not consume
  attachments. Standalone summaries use their own journal and source gates.
  [State and recovery](../../.agents/docs/STATE.md).
- Keep complete proposal/result groups with `OrderedMessages`. Use
  `json::object` on original bytes to reject duplicate decoded keys before
  insertion. Neither check proves authority to send or replay.
