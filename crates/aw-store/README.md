# aw-store

Choose a backend explicitly. SQLite is the local default. Disable default
features for a JSONL-only or contract-only SDK. No automatic backend
selection, migration or network connection.

- [SQLite](../aw-store-sqlite/README.md): local owner, unchanged v81 format.
- [JSONL](../aw-store-jsonl/src/lib.rs): lightweight single-owner sessions.
- [PostgreSQL](../aw-store-postgres/README.md): native transactions on provisioned application data.
- [Shared contracts](../aw-store-api/src/lib.rs): capabilities are not grants.
- [Session SDK](../../.agents/docs/SDK.md): managed execution and history.
