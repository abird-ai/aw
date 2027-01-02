# aw-store-sqlite

Optional SQLite host crate for `aw-agent-core`'s journal interface. The headless core does not depend on this crate. Nodes are immutable; receipts precede effects. History never restores provider credentials or grants. See [SDK](../../.agents/docs/SDK.md) and [State](../../.agents/docs/STATE.md).

## SQLite schema v81

- The owner initializes a fresh Store from [schema.sql](schema.sql), the sole schema source. Existing databases require AW's unchanged SQLite `application_id` and `user_version = 81`. All older schemas are refused; there is no in-place migration.
- Owner/service holds `owner.lock` exclusively. Explicit trusted-local direct peers share the lock only with one another and require an existing current Store. They cannot initialize or restore it.

## Historical: Phase 10 / source 0.11.0

Schema 2 introduced pinned plans, summary operations/artifacts, additive/compact/one-shot application, source-read releases, dependency propagation and export controls. [Context implementation](../../.agents/docs/CONTEXT-FLOW-IMPLEMENTATION.md).
