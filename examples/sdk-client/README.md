# Independent local owner client

The default binary depends on `aw-client` and uses the local owner transport. With no argument it opens no connection. An explicit private same-UID socket returns handshake and bounded snapshot metadata:

```sh
cargo run --locked -p aw-owner-client-example -- /absolute/private/owner.sock
```

This accesses the existing owner's configured accounts and history. It is not a user-device inference bridge, a credential transfer, or a multi-user login.

## Drain a directory watch into SQLite

The `durable_changes` example drains an existing directory watch. It reads one page by default. With `--follow`, it keeps one attachment open, drains retained changes and waits for fresh Events. Ctrl-C ends observation. It uses the attached Rust SDK and a separate, application-owned SQLite database. Give it the original `fs.watch` operation key and a trusted Control v2 stdio bridge for the same host, caller, and Agent origin.

```sh
cargo run --locked -p aw-owner-client-example --example durable_changes -- \
  --follow "$STATE_DB" "$HOST_CALLER" "$ORIGIN_AGENT_REF" "$WATCH_KEY" -- \
  aw rpc --agent-stdio --session-id "$SESSION_ID" --state-dir "$AW_STATE" \
    --tools-mode read-only --tools-allow read,fs_watch --tools-root "$SOURCE" \
    --provider-profile "$PROFILE" --model-id "$MODEL"
```

Set `STATE_DB` in a private application directory outside the watched tree. Use the original owner's Session, tool root, working directory and provider configuration. The command shown opens the local Session as its stdio owner and requires the Store to be available. Use `--follow` for a continuous index. Reopening the owner between pages interrupts filesystem coverage and can queue a full scan at each attachment. A host that already owns the Store can supply its trusted stdio bridge after `--`. `HOST_CALLER` is the application's stable name for the configured host and principal. The supplied command establishes that trusted attachment. Each invocation checks the origin, original watch scope, filter, and stream against the saved database. For a whole-tree index, register a recursive watch for create, modify, remove, and rename.

- The first transaction saves the registration checkpoint and queues `.` for an initial scan. A change queues the affected relative path. A rename queues both ends. A coverage gap queues `.` again.
- Each page updates the dirty paths and checkpoint in one transaction. A concurrent reader that loses the checkpoint comparison discards its page. Restart the command with the same database to continue.
- To reconcile an entry, read its `(path, at_checkpoint)`, inspect current files under the application's authorized root, then commit the index update and `DELETE FROM aw_dirty WHERE path = ? AND at_checkpoint = ?` together in that same database. A newer invalidation of the same path survives that delete. A full scan acknowledges only its own `.` entry. If the product index lives in another database, give its update a durable replay or outbox strategy.
- An expired checkpoint requires a full scan. Re-run with `--resync-expired` before `STATE_DB` to record a fresh checkpoint and the scan obligation atomically. Stale scope and unavailable authorization preserve the last committed checkpoint for investigation.

The example retains reconciliation work. The application owns file reads, deletion of stale index entries, and the graph or search index.
