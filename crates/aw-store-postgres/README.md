# aw-store-postgres

Opt-in SDK adapter. The application owns the database, schema, roles,
tenant routing, migration and restore policy. No DDL on open. Do not use
a replica or grant untrusted users control over the schema or search path.

- `Postgres::from_pool(pool, namespace).schema("aw").open().await?`
  reuses a trusted `deadpool_postgres::Pool`. Use authenticated TLS for
  remote servers. The Unix `connect(config, namespace)` convenience path
  requires an explicit absolute local socket, user and database.
- `Namespace::new(store_id, tenant)?` pins the application's unique Store
  and tenant. `Writer::new(namespace, principal, generation)?` carries a
  host-authenticated fence. Provision one enabled generation per writer;
  never reuse it. Lock and replace the writer row transactionally.
- [Integration example](../aw-store/tests/admission.rs): fixture only,
  not an approved schema. Expose `aw_writers` and `aw_invocations` in the
  selected schema. Enforce unique operation and unique branch/Turn/attempt
  constraints. Only the trusted application may reserve the exact prepared
  request and canonical start. A grant or ID alone is insufficient.
- Borrow the native `tokio_postgres::Transaction` for `admit` or `status`.
  The owner must check authority and original intent under the same fence,
  roll back after failure or abandonment, and withhold dispatch unless the
  outer commit is confirmed. No automatic retry or checkpoint consumption.
  The SQLite equivalent requires `main` in an active write transaction.
- For plain text Sessions also provide `aw_sessions` and `aw_facts`.
  Session rows serialize changes; only the original cursor may append
  to its Run. A retired writer may deposit terminal facts but not attach
  the result to history. Reopening never inherits a live claim. An
  interrupted Run requires owner reconciliation. Under the current writer,
  `sessions.inspect_active(id, "main", turn)` reads the exact blocked head,
  original receipts and optional detached result. The claim remains blocked.
  A missing result does not prove non-dispatch. No recovery enrollment.
- `sessions.fork(&request)` checks an exact idle head and copies only
  completed Turns. For an application-owned workflow call
  `store.in_transaction(&mut tx)` with `fork(&writer, &request)` or
  `create(&writer, title, binding)` and link the provisional destination
  before commit. Inspect that destination after
  an uncertain commit. Never create a replacement on a missing reply.
- Current bounds: one `main` branch per Session, 4,096 Turns, 512 journal
  entries per Turn, 2 MiB per fact, 32 MiB per history or entry projection.
  Blocked-head inspection additionally admits one opening and one settlement.
  No automatic compaction, remote payment, backup or rich Host services.
