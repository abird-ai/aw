# aw-agent-core

Headless Rust Agent, conversation and extension contracts. No HTTP client,
terminal, web server or database required. Supplied as workspace source,
not a stable ABI. See the [SDK](../../.agents/docs/SDK.md), [host migration](../../.agents/docs/SDK.md#port-a-rust-host)
and [build status](../../.agents/docs/BUILD-STATUS.md).

- Use `Agent::prompt` for text or `Agent::generate` for selected providers,
  settings, schemas and [ordered input and output](../../.agents/docs/SDK.md#submit-ordered-text-and-media-in-rust).
  A trusted host supplies provenance through `generate_from`. A returned
  Turn can fail. Only `Generation::answer()` exposes accepted final parts.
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
