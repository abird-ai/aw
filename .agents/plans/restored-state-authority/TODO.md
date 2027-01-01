# Restored-State authority

Base: `39b90cd21d3a5cbbd9c6c185c07e4c0d48a2abf0` (resumed work).

Accepted/provenance checkpoint: `47ee8a03abecbb3aee84a49c0a590096d76ed1a7`.

**Resumed: offline review. Activation blocked.** No runnable activation, quarantine removal, final external-effect settlement or old Queue delivery is authorized. Keep the original Agent/TurnMachine/ToolPolicy/TurnJournal and Runtime, Actor, Message, Envelope with Next/Defer; snapshots and UI focus never mint authority.

## Committed

### `47ee8a03` — Original cold review

- [x] Original-owner cold inspection and exact-effect review REQUESTS are implemented; both filesystem and SQL quarantine remain. Copies can independently request review but neither gains execution authority.
- [x] Exact Session/branch/WriterEpoch, Actor generation, Process incarnation, source kind/ID/epoch/site/effect, payer/account/credential and immutable intent/result provenance remain distinct; uncertain commits demand inspection, not automatic retry.

### `2120dc69` — Offline inspection and restore fencing

- [x] Linux host [inspection](../../docs/STATE.md#inspect-a-quarantined-composite-linux):
  original owner of every Session, inert authority, matching archive and both
  markers. One pinned snapshot returns original risk counts and a separate
  generation-local count of exact review requests. No new journal or endpoint.
- [x] Check ordinary open, trusted direct and same-Store backup restore.
  Refuse original composite publication/staging paths and quarantined
  images; check the actual connection and staged copy before registration.
  The two-copy and missing-marker regressions both passed. Removing a
  marker is not recovery; local checks do not protect against hostile edits
  to the archive and State by a privileged operator.

## Uncommitted

- [x] Expose the same Linux inspection via [`aw quarantine-inspect`](../../docs/CLI.md#inspect-a-quarantined-restore-linux-full-cli).
  Return aggregate risks and review-request counts only. Missing paths
  are refused without initializing an ordinary State directory.

- [x] Use one bounded, ordered pass over original Tool events for counts
  and exact evidence in the pinned snapshot. Check the entire intent
  including authored origin and the single open parent in the same Run
  and site. Check kind against payload. The next event in that Run must
  be the child's receipt; an open child at EOF remains unresolved. Other
  Runs can interleave. Drop arguments at the Run boundary. Never infer a start
  from a receipt. The private review binds the original child rows and
  parent proposal, revision and Tool facts without changing ordinary
  Tool review identities.

The [W9 design](AW-P6-10W9-FRESH-HUMAN-AND-CROSS-CLONE-AUTHORITY-PREREQUISITES-2026-10-15.md)
details the still-blocked prerequisites. Its version references describe
the original checkpoint. Current composite verification requires
[SQLite v81](../../docs/STATE.md). A backup is not an upgrade from v80.
No schema, archive or JSONL changes.

**Decision before activation work:** designate the independent human
authorization origin, the service that can fence the old owner and all
clones, and authoritative accounting and host evidence sources. No local
flag, lock, signature or second database can substitute for them. Keep
any successful election distinct from authorization for new effects.

- [ ] Verify every unknown provider attempt against provider-owned usage/invoice or an independently verified human accounting disposition for its original payer/account/credential. Missing evidence stays possibly charged/unresolved, never zero-cost.
- [ ] Reconcile original Tool/OS effects from exact host/Process/site/intent/result records. Failed/interrupted signals do not prove the process stopped; unverifiable effects remain unresolved/abandoned for a fresh proposal, not successfully executed/rolled back.
- [ ] Reconcile Pending/Claimed/Accepted Queue and Actor Input/Control admissions individually against original Session/branch/writer facts. No old grants/admissions automatically survive and no historical Queue item auto-dispatches.
- [ ] Establish independent live-human presence and revocation: trusted-origin, single-use short-lived challenge bound to source Store/archive/effect digest, target Host/site, restored generation, fresh scopes and coordinator term. A verified user-presence/user-verification authenticator is required; copied signatures, local identity/model text and prior review hashes are insufficient. Never copy private authenticator credentials into State, model or audit.
- [ ] Provide an independent durable, linearizable single-winner coordinator CAS for original Store/archive across clones and old owner; monotonic terms survive crashes/restart/lease expiry/replay. Partition/unreachable coordination denies activation/effects; a local lock/TTL is not a global fence.
- [ ] Only after independent proofs and fresh authorization, design crash-safe transfer: inert target plus durable coordinator pending record, fresh owner/writer/Actor/Process generations and original CAS/fsync boundaries. Every uncertain outcome remains UNKNOWN; inspect the source of truth instead of retrying the side effect.
- [ ] Prove first-open zero old provider/tool/OS effects, zero historical Queue claims/unsolicited Actor admissions and no duplicate charge at every crash/reconnect boundary; all new effects need fresh human proposals, unique intent IDs, current credentials/exact grants and the original journal handshake.
- [ ] Require real competing-host/partition/quorum/rollback/revocation and authenticator lifecycle tests, plus copies of old consent/dry-run/review receipts rejected as bearer grants. Native Linux/Mac/Windows evidence is separate from optional E6.
- [ ] Keep user-visible progression factual: Quarantined → effects need inspection → review requested → independent evidence missing → eligible for new proposal review. No Ready/Resume/Activate control before its conditions truly hold; UNKNOWN is never green.
- [ ] If the threat model requires it, separately analyze fd-bound filesystem/SQL snapshots against privileged mounts/root; current inode anchoring is not that certification.
- [ ] Keep sensitive v1 composite/SQLite Tool outputs/prompts, ciphertext and master-key custody private. Generic ToolOutput encryption/erasure/rotation, credential-neutral publication and cloud/retention-law certification remain unimplemented; do not infer them from internal Linux backup tests.

## Tests and verification

- [x] A1, Linux: `cargo test -p aw-store --lib` (403 passed in the combined
  run). Covered missing or overlapping parents, out-of-order child receipts,
  concealed starts, changed same-ID terminals and independent cold clones.
  Private review binds child and parent rows, not another Run's events.
  No activation, external settlement or authority transfer.

- [x] Linux x86_64, isolated private State:
  `cargo test --locked --offline -j 2 -p aw-store --lib --tests --no-fail-fast`
  with eight test threads: 577 passed, one external member fixture ignored.
  Includes independent cold copies, missing file marker, same-Store backup
  restore, interrupted review commits and Process fencing. No live
  authenticator, remote coordinator, invoice or activation evidence.
