# Remote-device trust / remote-view backend checkpoint — 2026-11-14

**Status:** backend trust and protected AwNet Files/Git read protocol are implemented
and locally accepted in the current **uncommitted** tree at HEAD `c9aaf0e`.
Product remote Workspace integration is **not** accepted yet.

This slice deliberately does **not** enable remote Agent execution, PTY custody,
provider/tool authority, execution retargeting, fleet broadcast, browser target
switching, or an ambient remote filesystem. It establishes the reusable durable
authority/lifetime boundary that later Workspace remote views must consume.

## 1. Durable trust lease — SQLite v35

Schema v35 adds `remote_view_grants` and a narrow `aw-store::remote_view`
API.

A grant pins:

- exact Domain and hosted Workspace;
- Workspace revision and policy revision;
- target local Machine ID/Node ID, security epoch and capability revision;
- requester registered remote Machine ID/Node ID, security epoch and capability
  revision;
- paired AwNet peer ID/Node ID, security epoch and public key;
- stable user ID/principal and user security epoch;
- Domain policy revision and security epoch;
- exact portable device binding ID/device ID/public key;
- a bounded permission set: `files` and/or `git`;
- issued/expiry/revocation time and monotonic grant revision.

Issue requires the intersection of all of the following:

1. a live device-key `AuthenticatedStableUser`;
2. active stable user and exact user security epoch;
3. active Domain and exact Domain security epoch;
4. active Domain membership;
5. active imported portable device binding and active identity-continuity source
   grant;
6. currently trusted signed AwNet peer;
7. that peer explicitly registered as an active **remote Machine in the same
   Domain**;
8. active local target Machine;
9. one exact non-archived hosted Workspace on that local Machine;
10. bounded Files/Git permissions and TTL 5 seconds through 1 hour.

Pairing, a MachineLink route, a path, a Workspace label, or a grant ID alone is
never enough.

Every authorization re-reads current authority and fails closed when any pinned
fact changes. This includes user security epoch, Domain policy/security epoch,
membership, source-continuity trust, device binding, peer trust/security epoch,
requester/target Machine security or capability revision, Workspace revision or
policy revision, explicit revoke, or expiry.

Reconnect creates no authority. A fresh transport may reuse an unexpired durable
grant only while **all** pinned authority facts are still current.

Explicit persisted revoke is available to the grantee or current Domain
owner/admin. Independent upstream revocation does not need to rewrite the grant:
authorization simply stops succeeding.

## 2. Device-auth grant issuance — additive protocol

The existing Phase-30 device-key challenge remains the cryptographic admission
point. Remote-view grant issuance is optional inside that same proof.

Compatibility is additive:

- ordinary identity authentication remains **wire v2** and keeps the original
  `aw-user-device-auth-v2\0` transcript;
- remote-view grant issuance uses **wire v3** only when requested;
- absent remote-view fields are omitted from legacy v2 JSON.

The v3 device signature additionally binds:

- requested Workspace ID;
- exact sorted Files/Git permission set;
- remote-view TTL.

Server issuance is separately enabled by `remote_view_max_ttl`. Requested
Files/Git permissions must also be present in the current signed MachineLink
capability lease. If reply publication fails after issuance, the new remote-view
grant is revoked, just as a newly issued native auth-session token is revoked on
failed publication.

## 3. Protected AwNet read protocol

The Phase-18 Machine read protocol also remains backward compatible:

- ordinary Machine reads remain **wire v1**;
- only `ViewFileList`, `ViewFileRead`, and `ViewGitStatus` use **wire v2**;
- legacy v1 requests omit the new authorization field.

A remote-view read requires:

1. current MachineLink `FileRead` or `GitRead`;
2. current MachineLink `IdentityAuthenticate`;
3. the exact persisted remote-view grant;
4. the exact granted device private key;
5. a fresh server nonce and device signature for **every protected read**.

The read signature binds:

- MachineLink lease ID;
- request ID;
- grant ID;
- Domain ID;
- exact server-bound Workspace ID;
- device public key;
- target Node/store;
- requester peer Node;
- SHA-256 of the exact typed read request;
- fresh nonce.

The server authenticates the device through the existing Phase-30 portable
device verifier, re-authorizes the durable grant, performs the read, then
**re-authorizes the grant again immediately before response publication**.
A revoke/policy/epoch/device/membership change while a response is being
prepared therefore fails the final publication check.

The server mode itself is downgrade-fenced:

- a service bound to `remote_view_workspace_id` rejects every legacy v1
  Machine read;
- an ordinary Machine service rejects every protected `View*` read.

A client cannot negotiate FileRead/GitRead and then bypass the remote-view grant
by deliberately sending an older operation.

## 4. Evidence on the current uncommitted tree

Focused Store:

```text
cargo test --locked -p aw-store remote_view -- --nocapture
4 passed
```

Covers:

- reconnect under unchanged exact authority;
- explicit revoke;
- peer/requester/target/Workspace/user/Domain-policy/membership/device/source
  trust/expiry fencing;
- real v34 -> v35 migration through normal `initialize()`, preserving
  `store_id` and `PRAGMA quick_check=ok`.

Focused AwNet remote-view/wire:

```text
cargo test --locked -p aw-cli --bin aw --features net remote_view -- --nocapture
5 passed
```

Covers:

- legacy identity-auth v2 wire compatibility;
- exact MachineLink capability intersection for grant issue;
- legacy Machine-read v1 wire compatibility;
- signed read transcript binding;
- service-mode downgrade refusal.

All AwNet tests:

```text
cargo test --locked -p aw-cli --bin aw --features net 'awnet::' -- --nocapture
24 passed
```

This includes the existing real localhost QUIC pairing test.

Affected Store regression:

```text
cargo test --locked -p aw-store --lib
212 passed

cargo test --locked -p aw-store --test composite_design
7 passed
```

Strict affected-target Clippy is green for `aw-store --lib` and the `aw` net binary with `-D warnings`; formatting and `git diff --check` are green.

## 5. Remote Workspace projection parity — 2026-11-15

The first product-integration plumbing slice is now implemented in the current uncommitted tree after `aaab161`.

- generic `net` now has a bounded **remote Workspace wire v3** separate from legacy Machine-read v1 and protected narrow-read v2;
- it carries permission-scoped capability discovery plus the same read-only operation family used by the shipping Workspace controller: Files list/search/read and Git list/open/retained immutable Review;
- every v3 request remains inside the existing v35/device-key challenge and exact serialized-request hash, with grant reauthorization immediately before publication;
- projection errors remain typed read results rather than transport ambiguity;
- `net` does **not** depend on `aw-surfaces`;
- full/surface builds adapt an `Arc<SurfaceHost>` through `RemoteWorkspaceProjection`, so remote reads reuse the one existing bounded inventory/Review/root-identity implementation;
- remote capability projection is permission-scoped and forcibly reports `git_write=false`, `terminals=false`, empty Sites and zero terminal capacity;
- a real temporary Git fixture proves the exact retained sequence `GitList(changes) → GitOpen → Review(id)` on one projection;
- focused remote Workspace/projection tests: **5/5**;
- all AwNet tests: **34/34**, including localhost QUIC pairing;
- strict full-product binary Clippy with `-D warnings`: passed;
- `net`-only library check still passes (with the known unrelated `bind_execution_owner` warning). The pre-existing reduced-feature **binary** `subagents::Inner.state_dir` compile error is unchanged and not caused by this slice.

This does **not** yet make remote Workspace targets selectable. Route/rendezvous data remains intentionally browser-inaccessible.

## 6. Trusted host admission primitive — 2026-11-15

The current uncommitted tree now adds the next local authority boundary without exposing network or key material to the web library:

- `RemoteWorkspaceTargetAdmission` consumes a **server-issued active v35 grant**, trusted host `PunchOptions`, and private device `SigningKey`;
- admission rechecks route peer == granted target node, current local AwNode == granted requester node, current paired target peer trust, active registered remote Machine in the exact Domain, Domain policy/security epochs, stable user/security epoch, and active local device registration for the supplied key;
- revoked/expired grant, route drift, wrong device key, user epoch drift or Domain policy drift fail closed;
- the private admission object is deliberately non-serializable and its `Debug` is redacted;
- it mints a fresh opaque `rwt_...` descriptor containing only `{id,kind,label,files,git,expires_at}`;
- descriptor serialization excludes node IDs, rendezvous room/address, grant ID, Workspace ID and device public/private key;
- derived remote requests ask only for the exact Files-or-Git capability plus `IdentityAuthenticate`;
- `SessionStore::identity_device_key` is a new non-mutating owner lookup used to prove the host key is still an active device instead of silently registering/reactivating one;
- the web **library** remains independent of AwNet: it defines only a secret-free target descriptor plus a `RemoteWorkspaceTargetRouter` trait; the binary-owned registry implements that trait and captures every route/grant/key secret;
- direct descriptor HTTP regression: **1/1** proves the target descriptor is visible while representative secret/authority strings are absent;
- admission regressions: **3/3**, including post-admission local-device revocation fencing;
- all AwNet: **34/34**, including real localhost QUIC pairing and the v3 SurfaceHost Git parity tests;
- reduced `net+surfaces` library check passes with only the known pre-existing `bind_execution_owner` warning;
- strict full-product binary Clippy with `-D warnings`, formatting and diff checks pass.

## 7. Private grant loader, registry and read router — 2026-11-15

The current uncommitted tree now consumes the admission primitive in the binary owner path:

- `aw web --web-remote-target OWNER_PRIVATE_JSON` is repeatable and is accepted only by local single-user web mode with durable owner state;
- every target definition is read through platform-verified owner-private custody, is versioned, bounded to **64 KiB**, and contains only host-side network/identity configuration;
- before any network connection, startup rechecks the configured peer is currently trusted, the exact Domain is active, the peer is an active registered remote Machine in that Domain, and the supplied private key maps to an active local identity device;
- startup then runs the existing Phase-30 device-key identity-auth request with the exact Files/Git MachineLink permissions and obtains a fresh server-issued v35 grant for the exact Workspace;
- `RemoteWorkspaceTargetAdmission` performs the second local grant/route/user/Domain/device check and the result enters a binary-private `RemoteWorkspaceTargetRegistry` keyed only by its random opaque `rwt_...` ID;
- the registry revalidates local authority on **every** descriptor refresh and every action, so local device revoke or Domain/peer drift fences an already-visible target immediately;
- target capability discovery asks at most one Files and one Git request, requires both to report the same source/root when merged, and forcibly keeps `git_write=false`, `terminals=false`, empty Sites and zero terminal capacity;
- only typed `View` operations are translated to v3; non-View commands never reach AwNet;
- safe remote `Denied`, `Conflict` and `Limit` states map to equivalent Workspace errors, while transport/protocol/storage details collapse to a generic unavailable result;
- `/api/workspace/target/capabilities` accepts only `{target_id}`;
- `/api/workspace/target/action` accepts only `{target_id,command}` and `command` must be `View`; forged extra route fields are rejected by `deny_unknown_fields`;
- both endpoints run through the existing bounded surface worker pool and recheck browser authentication before and after the blocking remote request;
- CLI parse regression: **1/1**;
- private registry regressions: **2/2**;
- target admission regressions: **3/3**;
- target descriptor HTTP regression: **1/1**;
- target action HTTP regression: **1/1**;
- all AwNet: **34/34**;
- reduced `net+surfaces` library check passes with only the known pre-existing `bind_execution_owner` warning;
- strict full-product Clippy with `-D warnings`, formatting and diff checks pass.

Owner-private target config v1:

```json
{
  "version": 1,
  "peer_node_id": "node_...",
  "room": "<64 lowercase hex chars>",
  "rendezvous": "host-or-ip:port",
  "domain_id": "dom_...",
  "workspace_id": "ws_...",
  "device_key": "/absolute/owner-private/device-key.json",
  "permissions": ["files", "git"],
  "lease_secs": 60,
  "view_ttl_secs": 600,
  "listen": "0.0.0.0:0",
  "stun": [],
  "timeout_secs": 30
}
```

Defaults: `lease_secs=60`, `view_ttl_secs=600`, `listen=0.0.0.0:0`, empty STUN list and `timeout_secs=30`. Lease is bounded to **5..=300s** and view TTL to **5..=3600s**. `device_key` must be absolute. Neither the config body nor the device-key body is ever serialized to browser state.

## 8. ActiveTarget follower/pin browser integration — 2026-11-15

The current uncommitted tree now consumes the opaque target registry in the V1.5 browser without widening execution authority:

- the compact Workspace breadcrumb exposes **ActiveTarget = Local | opaque remote Machine** only when remote descriptors exist;
- target discovery is passive: `/api/workspace` returns descriptors, but no remote MachineLink/read is opened until explicit selection;
- remote selection calls only the opaque target capability endpoint, then follower reads use only the opaque target action endpoint;
- target-switch requests are sequence-fenced so a late remote capability response cannot overwrite a newer selection;
- Files/Git containers are `FollowActiveTarget`: their navigator presentation is snapshotted and recreated on the new exact root when that kind is granted;
- contained File/Diff previews are intentionally cleared instead of reopening the same path/inventory on another Machine;
- an explicitly broken-out File/Review becomes a per-document **PinnedResource** with the immutable current source/scope and a reader bound to the target transport at pin time;
- pinned caches survive follower source replacement and refresh only through their original transport; they cannot move into a new follower scope;
- closing a standalone pin back into a still-live contained preview explicitly unpins it;
- Review and Build PTY capability is derived from the Local owner source, not ActiveTarget, so remote selection cannot create, remove, claim, resize or retarget a PTY;
- Agent/session/draft/composer state is not part of target switching; source-level regressions assert the selector path contains no Session-open or terminal effect call;
- reconnect restores the selected opaque target only if it is still advertised; disappearance clears followers and reports the loss, never silently selecting Local;
- production Vite build and focused browser/controller tests: **85/85**;
- full-product `cargo check`, strict Clippy `-D warnings`, formatting and diff checks pass.

A fresh embedded Chrome render for this new selector was not established in this turn: the L5 synchronous build wrapper repeatedly terminated during final linking before `target/debug/aw` was replaced, with no compiler diagnostic. The previous V1.5 screenshot matrix remains valid for its previously accepted states but is **not** evidence of live remote-target switching.

## 9. Production server CLI enablement — 2026-11-15

The current uncommitted tree now exposes the already-implemented grant/projection backend through explicit production server commands:

- `identity-auth-serve` gains `--remote-view-max-ttl SECONDS` plus repeatable typed `--remote-view-grant files|git`;
- TTL and surface policy require each other, so there is no half-enabled remote-view grant mode;
- the identity-auth MachineLink always grants `identity-authenticate` and adds only the explicitly configured File/Git read capabilities;
- `machine-service-serve` gains optional `--remote-view-workspace WORKSPACE`;
- remote-view serve mode requires explicit `identity-authenticate` plus file-read and/or git-read grants;
- remote-view Machine service accepts only the exact Workspace ID, rejects a simultaneous Domain selector, and requires that Workspace to be active, hosted, and bound to this exact local Machine;
- the server then creates one retained read-only `SurfaceHost` over the host-selected `--root`, wires `SurfaceRemoteWorkspaceProjection` into Machine service v3, and remains resident across fresh MachineLink transports so retained inventory/Review IDs keep one exact source/scope lifetime;
- absent these flags, legacy identity-auth and ordinary Machine-read behavior is unchanged;
- `SurfaceHost::new` now requires an absolute shell only when `allow_terminals=true`; read-only hosts no longer need a fake shell path;
- focused CLI opt-in, exact capability, and downgrade-fence tests pass;
- full `aw-surfaces` with trusted test environment: **35/35**;
- isolated full-product `cargo check` and strict Clippy `-D warnings`, format and diff checks pass.

The remaining product boundary is now purely the real production-authorized two-node continuity→grant→remote target selection→Files/Git/Review→reconnect→revoke acceptance plus offline/stale presentation. No hand-authored continuity snapshot may substitute for that gate.

## 10. Still open before remote views are a product feature

This checkpoint does **not** claim completed remote views.

Still required:

- a production-authorized two-node device-continuity -> grant -> explicit
  ActiveTarget selection -> exact remote root/worktree Files/Git/Review reads ->
  reconnect/re-read -> revoke acceptance run;
- live browser/native verification that target switching preserves Agent Session,
  unsent draft/caret and Local PTY inventory/input/resize owner while follower
  Files/Git rebind and standalone pins remain on their original source;
- remote Agent/member view authority where applicable; this slice covers
  stable-user member identity plus Files/Git only;
- offline/stale presentation behavior in native/browser Workspace;
- live browser/native geometry/focus/draft/Agent-preservation acceptance;
- post-ACK arbitrary process/network partition semantics;
- remote/distinct-Actor PTY custody;
- macOS/Windows PTY custody and broker crash/reboot restoration;
- actual Windows retained-directory runtime acceptance.

Do not manufacture the two-node proof by hand-authoring an identity-continuity
snapshot that production source export would not authorize. Reuse the real
Phase-30 continuity path when the product remote-view integration supplies both
actual Machines/Domain context.

No remote view may locally fall back or retarget an existing Session/Agent.

## 11. Real two-AwNode production gate checkpoint — 2026-11-15

The production path has now been exercised on L5 with two fresh independent
file-backed durable state roots and public `aw` commands only. No SQLite
authority, continuity state or v35 grant was hand-authored.

### 11.1 Production authority established

The executed path reached:

1. direct QUIC pair/trust;
2. source Domain/device creation and explicit target remote-Machine
   registration;
3. signed Workspace writer handoff A → B;
4. target replica explicitly registering the exact trusted recorded control
   AwNode as requester remote Machine;
5. real Phase-30 continuity accept + signed sync;
6. requester device-key proof;
7. identity-auth server explicit Files+Git remote-view policy;
8. real **server-issued v35 grant**;
9. owner-private `aw web --web-remote-target ...` admission;
10. opaque `rwt_...` descriptor visible to browser state with peer/room/
    Domain/Workspace/grant/device-key material absent.

The replica bootstrap required two narrow production fixes, without importing
Domain-admin authority:

- `register_remote_machine` may operate on an imported replica Domain only for
  the exact trusted `workspace_replica_domains.source_node_id`; ordinary
  Domains still require owner/admin + Domain-authority write;
- v35's active-member fence on a replica-only Domain may use only the active
  portable Phase-30 binding from that exact recorded source. Local authoritative
  Domains continue to require a real active `domain_memberships` row.

Focused regression extends the existing continuity/Workspace-replica flow
through explicit Machine registration and real Files+Git grant issue/
authorization. Post-cleanup evidence: v35 **4/4**, Phase-30 → explicit replica
Machine → v35 **1/1**, writer handoff/failback **1/1**.

### 11.2 Protected service lifetime and rendezvous hardening

The live gate also exposed and fixed two independent production issues:

- a Workspace-bound remote Machine service must remain resident: one retained
  `SurfaceHost` now owns stable source/scope and retained immutable Git
  inventory/Review IDs across fresh MachineLink transports; ordinary Machine
  service remains one-shot;
- reusable rendezvous now remembers only exact recently matched
  `(node_id, nonce)` generations and ignores late retransmits from those exact
  generations. A new nonce is immediately eligible to reuse the room.

The exact-generation regression passes **1/1**. Same-room live isolation also
proves two consecutive `net punch` routes and two consecutive one-shot Machine
services succeed.

### 11.3 Current blocker: first protected read from live web owner

The gate is **not complete**. The first
`POST /api/workspace/target/capabilities` returns HTTP **503** while the same
`aw web` process owns the requester store.

Diagnosis-only logging was added temporarily and removed before this checkpoint.
It established:

- rendezvous/QUIC gets far enough for client `connection.open_bi()` and server
  `connection.accept_bi()`;
- the client send half is already closed before writing the first 4-byte
  RouteHello length: Quinn `ClosedStream`;
- the server receives a zero-byte FIN: `FinishedEarly(0)`;
- browser-facing output remains the intended bounded generic
  `remote Workspace target unavailable`.

Isolation evidence:

- plain Machine FileRead on the same two durable nodes succeeds;
- identity-auth followed by same-room plain Machine FileRead succeeds;
- two sequential same-room one-shot Machine services succeed;
- real remote-view v3 grant issuance succeeds; after cleanly stopping the
  `aw web` owner, the same durable requester state + same room performs a plain
  Machine FileRead successfully;
- the remote HTTP worker already uses `tokio::task::spawn_blocking`, so the
  defect is not simply blocking network I/O directly on an async HTTP task.

The remaining engineering target is therefore the **in-web-owner protected-read
direct-route/QUIC stream lifecycle/context**. Do not weaken:

- v35 grant/device/member/Machine fences;
- local owner lock/custody;
- opaque browser target secrecy;
- exact-source retained File/Review semantics;
- no-Local-fallback behavior.

### 11.4 Not yet accepted

Because the first protected read is blocked, do not claim:

- production Files/search/File read;
- Git inventory/open/retained immutable Review;
- reconnect/re-read of an exact retained source;
- revoke → stale/unavailable/no Local fallback after a successful protected
  read;
- live non-empty draft/caret and PTY preservation during remote selection.



## 12. Protected-read framing and real two-node qualification — 2026-12-10

The production gate from §11 is reproduced on signed base `abf9d71`
using [the stock two-node fixture](../../../examples/sdk-client/test_remote_workspace.py).
The first capabilities request returned 503 after successful ordinary
pair/trust, writer handoff, explicit replica Machine registration, Phase-30
continuity, real device proof, target-issued Files/Git v35 grant and opaque
browser target. Temporary type/stream-only diagnostics (removed) located
ClosedStream at **RemoteViewReadProof**, and FinishedEarly(0) at the server's
corresponding read, not RouteHello in this execution. The prior route
diagnosis is historical; the actual direct route succeeded.

`src/awnet.rs` separates bounded intermediate frame transmission
(`write_open_frame`) from final send-half finish and peer acknowledgement
(`write_frame`). `src/awnet/services.rs` uses the intermediate form for the
protected read's request/challenge; proof and response remain final frames.
No wire schema/version, grant, signature/transcript, peer, root, Store,
lease, or publication revalidation changes. V1/v2 final response limits
remain 16 KiB. V3 Workspace final responses reuse the existing 4 MiB data
frame bound over the complete response envelope, rather than the small
control limit. The handshake and proof remain small bounded frames.
Oversized data is still refused, not truncated or rerouted.

Executed (optional fixture, not a new routine broad gate):

```sh
PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_remote_workspace.py --aw target/debug/aw
```

The real private L5 stock executable uses two disposable durable state
roots and loopback reusable rendezvous. No hand-authored DB, identity
continuity, grant or authority. The fixture exercises the actual web
owner HTTP API and resident target Machine service across fresh QUIC
connections: exact opaque capabilities (no peer/domain/workspace/key
route material); Files listing, search and exact file text; a >16 KiB
file transported losslessly; real Git changes inventory/open and
immutable Review. A fresh HTTP client to the same live owner recovers
the exact source/scope and retained Review after external change of
working bytes; new File shows the changed content. Forged source
returns 403 source_changed. Original local Session/identity/Turns/busy
unchanged; same-name local file remains untouched.

Revocation: stop only the target service; use public
`identity continuity-revoke` on the target's original accepted source
grant. Reopen the same target Store; requester retains its original
issued view grant and live web owner. The first immediate restart
attempt timed out (no data); the final run allowed the retired
service's unmatched 12-second rendezvous registration to expire
(13-second fixture wait), then the target explicitly denied the old
request because its portable device binding was unavailable/stale/
revoked. Requester received bounded 503, no remote bytes or Local
fallback. This is genuine source-trust revocation, not direct v35
grant-row revocation or seamless immediate server restart. The
fixture wait isolates authority from rendezvous lifecycle; it is not a
product fix. Immediate rematch and clearer bounded revocation reporting
remain open. A denied request currently ends the resident server.
Store-level direct grant-row revocation is separately qualified.

**Executed validation:** full stock CLI build; all 35 AwNet binary
tests; four Store remote-view tests (including direct revoke); strict
full CLI Clippy; reduced net library check; exact scoped rustfmt and
diff checks. Real two-node fixture passed with final revocation after
the specified wait; first-read reproduction was run before the fix.
No actual browser rendering/caret/PTY interaction or native remote
client qualification in this fixture. Live browser acceptance, broader
remote views, custody/partition and platform gates remain open.

Next: investigate unmatched retired registrations and bounded
resident read denial/reconnect, without auto-replaying effects or
weakening peer/Workspace/device fences. Preserve exact original
retained view identity, no Local fallback and no Agent/PTY retarget.


## 13. Immediate rematch and resident denial — 2026-12-10

Closes the specific stale-unmatched-registration and proof-stage denial
follow-up from §12. The reusable rendezvous used to consume a match as
soon as it received two signed registrations, even if one UDP endpoint
belonged to a stopped service. The live requester then left rendezvous
for a dead route. Waiting for registration expiry was not a solution.

Shared `src/awnet/reachability.rs` now retains at most two current
registrations per pending room and requires both exact generations to
echo a fresh match challenge before releasing a pair. The challenge is
bound server-side to exact signed registration contents, observed UDP
address and both current generations; a replacement invalidates both
confirmations. A third identity cannot replace either pending identity.
Expiry drops only the expired side where the other is still eligible.
The last confirmed pair per room is retained within the existing room/
packet/time bounds to replay the exact final Ready if lost; a stale echo
cannot confirm a replacement. No application request is dispatched or
replayed by rendezvous. The broker remains untrusted route discovery;
existing peer identity, signature, certificate-pinned direct QUIC and
MachineLink/Store authority checks remain unchanged.

Wire compatibility: the initial signed v1 Register is unchanged.
Reusable service adds an optional confirmation echo and Confirm/Ready
responses correlated to the exact room and recipient nonce. Updated
clients accept the legacy Peer response only before confirmation;
the legacy one-shot service remains unchanged and was exercised.
An old client cannot complete the new reusable confirmation protocol;
update both ends for the new guarantee. An old reusable broker remains
legacy behavior, not qualified for immediate rematch. No new durable
schema or Machine-read wire version. This proves replacement of an
unmatched retired generation, not that an arbitrary crash after both
peers confirm cannot lose a route. No automatic replay after a Machine
request has begun.

`src/awnet/services.rs` preserves the original proof and publication
fences. After the protected proof exchange, a v3 Workspace
authorization denial (including final revalidation) is the existing
typed RemoteWorkspaceResponse::Error/Denied with no private authority
facts or data projection. The client maps it to HTTP 403/read_denied.
The resident serving loop can continue; ordinary v1/v2 semantics and
configuration/peer admission failures remain fail-closed. Malformed
protocol/transport errors outside this qualified denial path are not
silently treated as successful reads. Machine service async exchange
has the selected route timeout as a separate bound; this is not a hard
wall-clock deadline for synchronous filesystem/Git work or the entire
rendezvous/QUIC/cleanup lifecycle.

**Executed on L5:** the existing stock two-durable-AwNode fixture
`examples/sdk-client/test_remote_workspace.py --aw target/debug/aw`
passed twice with the new lifecycle. The focused state regression
`rendezvous_replaces_retired_generation_before_releasing_pair` explicitly
registers a retired generation, a live requester, then a replacement,
proves the old echo cannot release the pair, and checks the cached
exact-recipient Ready. The full fixture starts the live request before
the replacement service with short scheduling delays (0.35/0.3s),
without the previous 13-second expiry wait. It verifies:

- All §12 protected read/large File/Git/Review and same-live-owner
  reconnect checks.
- Immediate serving owner replacement under the same still-valid
  original grant: fresh capabilities expose a new source; old Review
  source is rejected, explicitly refreshed exact File is readable.
  No automatic retarget of a retained view or restoration of a dead
  SurfaceHost inventory.
- Stop only target, revoke its accepted portable identity source via
  real public CLI, immediately restart against same rendezvous/room.
  Two consecutive old-grant protected reads receive the exact bounded
  403/read_denied, no source data or Local fallback. Target emits typed
  denied results and remains alive after both.
- Final run additionally exercised legacy one-shot rendezvous with the
  actual stock net punch commands and asserted the resident processes
  were still running. No real credentials, model calls, external service
  or host policy changes.

Full CLI build, 35 AwNet binary tests, 4 Store remote-view tests,
strict full CLI Clippy and reduced net binary check passed (nine
feature-cut dead-code warnings in reduced binary). Final small timeout
wrapper formatting cleanup was rebuilt, reran the full two-node fixture
and strict Clippy. Exact scoped formatting/diff checks passed.

Direct persisted grant-row revocation is still only Store-tested;
this live fixture revokes its underlying identity continuity grant.
Remaining product gates: owner-facing exact remote-view grant lifecycle,
live shipping-browser/native selection and draft/caret/PTY preservation,
remote Agent/member and offline/stale views, post-ACK partition/crash
and PTY custody. Keep reserved UX opaque; native Windows/macOS and
other-owner visual gates individually tracked. Checklist remains 232/240
because the original broad acceptance rows are not fully closed.


## 14. Exact persisted grant management — 2026-12-10

The original Store grant is now manageable through the existing private
identity CLI (no parallel authority service):

```sh
aw identity remote-view-grants WORKSPACE_ID --state-dir "$TARGET_STATE"
aw identity remote-view-show GRANT_ID --state-dir "$TARGET_STATE"
aw identity remote-view-revoke GRANT_ID --state-dir "$TARGET_STATE"
```

Exact Workspace/Grant IDs only; no display-name selection. List at most
128 recent visible rows, active/unexpired first; show and revoke use
one exact ID, including historical rows. Persisted active status is
not proof of current authorization: every read retains all original
device/peer/Domain/Machine/Workspace/expiry fences.

`crates/aw-store/src/remote_view.rs` uses one shared management
predicate for list/show/revoke. The active known grantee and current
Domain owner/admin retain their previous authority. The local
continuity accepter (already authorized to revoke the entire accepted
source) can now inspect/revoke the narrower exact imported-device
grant, via the matching domain/user/binding/device/public-key and
accepted source. This is intentional local management scope, not
Domain membership/admin elevation or permission to issue/read grants.
Unrelated users cannot inspect or revoke; absent and unauthorized
exact IDs give the same denial. Revocation changes only the exact
grant state/revision/timestamps, with an existing security audit event
in the same writer transaction. Repeated revoke conflicts; inspect
the original row after a lost response. No renewal in place,
new schema, bearer credentials, or browser management route.

`src/resources_cli.rs` reuses IdentityStoreArgs and the exclusive
owner opening. Maintenance while the target service holds owner.lock
is refused. Stop the selected target owner before using this CLI;
restart afterward. The original requester can remain live, retaining
its original issued grant. This qualifies direct persisted-row revoke
against a live requester, not in-place management of a running target
owner. If uninterrupted target management is required, use an
explicit authorized operation of that original owner in future;
do not bypass owner.lock or introduce an implicit listener.

Executed L5 tests:
- Five Store remote-view tests, including exact non-admin continuity
  accepter, unrelated known user, mismatched device binding, exact
  selection, sibling grant remains authorized, and repeated-revoke
  conflict without changing the original revision.
- Full stock CLI build and the extended real two-AwNode
  `examples/sdk-client/test_remote_workspace.py` passed twice, final
  run including fresh explicit issuance. All earlier protected
  Files/search/large File/Git/Review, old-source refusal, immediate
  rematch and legacy one-shot route remain qualified.
- Target CLI listed/inspected the actual server-issued grant and
  refused display-name lookup; no browser descriptor grant/key
  disclosure. Second owner opening refused while target service
  was live. Stop target, revoke exact grant, reobserve persisted
  row/revision, verify original continuity source still active;
  restart immediately with original requester still connected.
  Two exact HTTP 403/read_denied results, resident remains live,
  no data or Local fallback. The new requester owner then performs
  real explicit device authentication; a different grant and
  opaque target ID are issued, old revoked row remains unchanged,
  old target is refused, new exact File read succeeds.
- 35 AwNet binary tests, strict Store/CLI library/binary Clippy and
  reduced net binary check passed (nine existing feature-cut warnings).

No actual rendered browser/caret/PTY or remote Agent/member
qualification is implied by this API fixture. Next shipping-client
custody, broader remote views, offline/stale and partition/PTY gates.
Keep native Windows/macOS and other-owner visual gates separate.

## 15. Shipping renderer target selection — 2026-12-10

Uncommitted L5 continuation from Section 14, main and recorded
origin/main both at abf9d718a22fec7b7cbc8429593da6c46ec64990.
Do not discard the earlier dirty paths or inspect reserved UX.

The existing two-AwNode fixture now optionally drives the stock
embedded browser with private Chrome/Xvfb and Node CDP. One fake
loopback provider completion persists the original local Session;
the original requester, browser and real PTY stay alive. File and
Review breakouts use their own exact retained readers, not a simulated
SurfaceHost. One genuine capability response is held at the renderer
boundary to exercise stale selection, with no forged response.

Two actual pre-fix failures:
- Source publication notified mounted navigators before the matching
  reader mode and opaque target were installed. Remote scope requests
  reached Local and received 403. Review/Build disappeared.
  `web/src/main.jsx` now batches the entire source/follower/reader/
  active-target transition using Solid's existing batch primitive.
  Rebuilt the shipped `web/dist/app.js` with the existing web build.
- With the atomic transition, remote selection and original draft,
  selection and PTY passed, but concurrent Files/Git reads returned
  unavailable. Each independent reader opened a one-shot rendezvous
  generation against the same resident room. The existing registry
  `src/awnet/remote_workspace_registry.rs` now gates transport by
  configured rendezvous address and room, sharing a guard across
  admissions to that room, with authority revalidation after
  acquisition. Existing HTTP surface admission bounds in-flight
  work; distinct rooms do not share a global lock. No change to
  permission or protocol, no retries, Local fallback or schema.

Executed on L5: locked/offline stock CLI build, 5 Store and 35 AwNet
tests before this cut, 65 focused Node controller/browser tests,
strict Store/CLI Clippy before this cut and strict affected CLI
Clippy after the route guard. The final HTTP-only fixture, now with
parallel Files/Git requests, passed all prior exact grant lifecycle,
source replacement and fresh issuance checks. Existing real native
Linux PTY migration fixture (parser mode) passed same root owner,
PID, exclusive input, no replay, Ctrl+C and termios restoration.
Native remote target selection is not exposed by the current
shipping CLI; this local native qualification is not remote parity.

Renderer prerequisites: Node with built-in WebSocket, Chrome, Xvfb.
The L5 sandbox lacked default fontconfig and Chrome aborted in Skia;
a disposable process-local fontconfig referencing installed DejaVu
fonts resolved it without any host mutation. See SDK-client README.
Initial and retained renderer phases passed after both fixes:
Local-to-Remote-to-Local, exact read routes, independent pinned File
and immutable Review, refreshed remote File after content change,
retained Review across Local selection, a late capability response
does not override newer Local selection, and same original composer
node, draft, backward selection, PTY ID, shell PID and input lease.
No second PTY claim or release on target switching.
Replacement and revoked phases also passed, completing the entire
real two-node rendered fixture (exit 0): original pinned File/Review
reject old source with 403 and scrub data, new exact source opens
only after explicit selection, revoked fresh pin receives 403 and
shows unavailable (no Local content), original composer and same
shell/lease still operate, and explicit stop stops that exact PTY.
Original saved Session/branch, identity, turns and busy state unchanged;
fake provider called exactly once. Reissued grant remains separate.

Final AwNet binary test invocation alongside the two integration
runs reported 34/35: existing remote_file_view_reuses_exact_surface_source_and_scope
returned Denied once. A subsequent serial run of all 35 passed.
Cause of the intermittent parallel failure was not established;
do not treat it as resolved. Strict CLI Clippy, final rustfmt on
the changed Rust file, JS/Python syntax, 65 Node tests and scoped
diff whitespace checks passed.

Checklist remains 232/240 until broad acceptance rows are closed.
Keep native remote selection, remote Agent/member views,
offline/stale presentation, post-ACK partition, broader PTY custody
and platform/other-owner gates open.

## 16. Native remote Files selection — 2026-12-10

Executed on L5, uncommitted, against the retained §12–15 changes.
Native Workspace now accepts repeatable `--workspace-remote-target
OWNER_PRIVATE_JSON` on `aw workspace open local` with durable SQLite
and workspace/net/surfaces features. The owner-private configuration
and actual grant admission are the same as web. The read-only router,
descriptor and typed errors live in aw-surfaces; web reexports the
surface-enabled contract. No new dependency, network protocol,
schema, owner, credential path or execution authority.

The existing native palette searches Remote Files and selects the
exact opaque admitted target. This intentionally opens an independent
scoped Files container, not a global execution target. Capabilities
and list/search/read execute on the existing bounded Files worker,
through the existing shared route guard. The reader binds the exact
target/source/scope, verifies the response envelope and operation,
and cannot interpret a remote root as a local filesystem path.
Local Files behavior remains unchanged. Remote-prefixed layout scope
IDs are display bindings only; even restored ones cannot be rebound
to a local folder. Local terminal launch from a remote Files context
is refused; an existing local PTY remains independently selectable.

Conservative first-cut loss policy: a current remote read failure
retires that exact scope, cancels its work, clears cached bytes,
derived rendering/selection/find and directory data, and leaves
the descriptor unavailable. Explicitly opening an admitted target
creates a new scope; there is no automatic fallback or replay.
Periodic expiry/withdrawal detection without a read, transient-offline
recovery, native Git/Review and Agent/member views are not yet
qualified by this slice.

Real stock two-AwNode `test_remote_workspace.py --aw target/debug/aw
--native` passed end to end. All prior HTTP lifecycle checks pass;
then an actual private native TTY starts with its own fresh issued
grant and one loopback-provider seeded local Session. It retains
a Local File and live local shell, opens the same relative name from
the remote target through the palette, renders the distinct bytes,
and verifies saved scope/tab/terminal IDs. Actual reconnect-as-local
and terminal launch are denied. A draft insertion at the prior caret
renders at its original position; the original shell PID continues.
The target owner stops, revokes precisely the native grant row using
the owner CLI, and restarts. Refresh refuses the remote scope while
the original native requester stays alive; its Local File still
reads and the original shell PID and terminal ID still match.
Explicit quit-all exits cleanly and termios is restored. Durable
Session inspection confirms exactly one new Session/seeded turn and
one fake-provider call, no draft submission or changed Local bytes.

The first three native fixture attempts exposed TTY assertion issues,
not a diagnosed product read failure: differential ANSI text omitted
unchanged letters and the narrow split clipped the remote marker.
The fixture now maximizes the exact preview, strips ANSI controls,
and requests a full redraw via disposable PTY resize when necessary.
The final full build and end-to-end run pass. Focused native Files
controller 12/12 and binding/worker 5/5 pass. The new controller test
also checks exact draft/caret and Agent identity, scoped retirement
and independent local data. Final strict affected all-targets Clippy
(`-p aw-surfaces -p aw-cli --all-targets -- -D warnings`) passed.
Locked/offline checks also passed with `workspace,net,surfaces`
(no web), `workspace` alone, and the `web` lib without surfaces.
Reduced builds emit unused-code warnings; no reduced-feature
warnings-as-errors claim. No native Git/Review qualification here.

New source paths include crates/aw-surfaces/src/lib.rs,
src/main_full.rs, src/web.rs, src/workspace/files.rs and
src/workspace/files/remote.rs, src/workspace/ui.rs and its
async_work, commands, files_views, git_views and render modules,
plus examples/sdk-client/remote_workspace_native.py. Preserve the
older dirty AwNet and browser changes, including the updated
registry and the shared fixture. HEAD and origin/main remain
abf9d718a22fec7b7cbc8429593da6c46ec64990. No commit/push.

Remaining priority: native remote Git/immutable Review must reuse
the remote view contract, not create a fake local Repository;
then remote Agent/member views, offline/stale/expiry behavior,
post-ACK partition and remaining PTY custody/platform gates.
The overall original checklist remains 232/240.

## 17. Native remote Git and immutable Review — 2026-12-10

Uncommitted L5 continuation of §§12–16, HEAD and recorded
origin/main still abf9d718a22fec7b7cbc8429593da6c46ec64990.
Preserve all earlier dirty paths, no reserved UX access.

Implementation:
- Extract a shared native exact remote reader and admitted target
  catalog in `src/workspace/remote.rs`. The existing Host retains
  the original private aw-surfaces router; Workspace presentation
  owns the catalog, not its Files registry. Separate Files and Git
  selection permissions, exact target/source/scope envelope checks,
  and verified GitOpen worktree scope transitions; no new owner,
  wire protocol, Store schema, grant path or execution authority.
- Native Git uses the existing palette, bounded Git worker, tickets,
  origin/lifetime fences and pane/context bindings. Local and remote
  opens, inventory reads and retained Review checks share submission
  and panic completion handling. Queued retained reads check their
  exact binding before and after dispatch. Remote Changes/Worktrees/
  Branches use owner-issued inventory/item IDs, never a local path
  or an invented Repository. Worktree selection binds another
  remote context while old pinned Reviews keep their own context.
  Grouping/tree presentation is shared with Local Git.
- The cache owns either an Arc of the actual Local Review or an Arc
  of the remote display-only projection. The Local Access alone
  owns Repository authority. Renderer, syntax highlighting, find,
  viewport and selection reuse the common borrowed Review display.
  Remote presentation Review IDs include the random context ID plus
  the owner Review ID; identical owner Review IDs/paths in separate
  contexts cannot alias. Refresh reads the retained exact Review
  with its original source/scope and checks immutable projection
  equality; it never silently substitutes the current working patch.
  Remote Reviews cannot issue index operations or send feedback into
  the Local Agent; remote-context terminal launch is refused.
- As in §16, any current remote read failure conservatively retires
  the affected scope, removes its inventory/Reviews and invalidates
  derived display/find/selection. The descriptor remains unavailable;
  no Local fallback/rebinding, implicit execution or automatic replay.
  Independent scopes keep their own identities. This is explicit
  per-scope refresh qualification, not periodic lease/expiry
  detection or comprehensive offline reconnection. Continue those
  separately. A restored remote scope ID confers no grant.

Actual execution on L5:
- Existing two-AwNode native fixture extended, using its real
  private grant admission, CLI, TTY and disposable target Git
  repository. Native Remote Git opens Changes and pins an immutable
  Review; actual target file changes, exact refresh retains old
  bytes. Stage/feedback/local terminal launch refusal; branch
  comparison and separate existing worktree selection render
  distinct actual target content. The prior pin survives worktree
  selection and refreshes unchanged. Reconnect as Local refused.
  The semantic Git index remains unchanged.
- Stop target owner, revoke the exact native grant via CLI and
  restart. The same live native requester explicitly refreshes
  both remote Review contexts and its remote File: unavailable,
  data cleared, no Local fallback. Original Local File, durable
  Session, draft/caret, terminal ID and shell PID stay intact.
  One seeded fake-provider completion, no extra submission,
  explicit clean quit and restored termios. All prior HTTP
  framing/concurrent reads/replacement/rematch/exact grant/fresh
  issuance assertions pass as well. The complete
  `test_remote_workspace.py --aw target/debug/aw --native` run
  passed twice, including after the final catalog/worker cleanup.
- Focused real SurfaceHost regression exercises equal Local and
  remote Review ID/path with independent presentation bindings;
  separate read permissions, immutable refresh across content
  change, no remote index/feedback admission, retirement without
  changing Local Review/admission. Expanded Git tests 14/14,
  aw-surfaces library tests 35/35; final full native Workspace
  binary suite 206 passed, 0 failed, 1 existing ignored.
- Final locked/offline full CLI build, strict all-targets Clippy
  (`-p aw-git -p aw-surfaces -p aw-cli --all-targets -- -D warnings`),
  reduced binary checks `workspace,net,surfaces` and `workspace`
  passed. Initial Clippy found one collapsible conditional in
  retirement label cleanup; fixed before successful final run.
  Reduced builds each retain two existing dead-code warnings;
  no reduced-feature warnings-as-errors claim. Scoped rustfmt,
  Python AST syntax and diff whitespace checks pass.

Source paths include `crates/aw-git/src/review.rs`,
`crates/aw-surfaces/src/lib.rs`, `src/main_full.rs`,
`src/workspace/{mod,remote,files,git,ui}.rs`,
`src/workspace/{files,git}/remote.rs`, UI modules
async_work/commands/files_views/git_views/interaction/render,
and existing native SDK fixture `test_remote_workspace.py` /
`remote_workspace_native.py`. All inherited changes retained.
No commit/push or new dependencies.

Next: remote Agent/member exact read-only views on admitted targets;
reuse existing owner readers, enforce separate authorized
identity/disclosure scope and preserve Local Agent/composer/PTY.
Then offline/stale/expiry presentation and post-ACK crash/partition
and remaining PTY custody. No implicit target administration,
new schema, execution delegation, Local fallback or reserved UX
changes. Keep native Windows/macOS/other-owner gates separate.
Original Workspace checklist remains 232/240.

## 18. Protected remote Agent/member reader — 2026-12-10

Uncommitted L5 continuation of §§12–17. Existing main and recorded
origin/main remain abf9d718a22fec7b7cbc8429593da6c46ec64990.
Preserve all earlier dirty work. No reserved UX access.

Implementation:
- Add explicit RemoteViewPermission::Agents (wire `agents`) and
  MachineCapability::AgentViewRead (`agent-view-read`), including
  identity proof, server grant allowance, requester admission and
  exact typed Machine service authorization. Existing Files/Git
  grants and legacy SessionRead cannot imply Agents. Existing v3
  protected read framing and grant permission JSON are reused;
  schema stays 77 and there is no new dependency or protocol owner.
- Expose owner-admitted Agent capability and typed `agents` discovery /
  `agent` read through the existing Workspace router. Agent-only
  capabilities use an opaque source and scope plus generic Agents
  label, not an exported filesystem root label. The Agent request
  binds exact store_id, session_id, branch_id and source/scope; the
  ordinary SurfaceHost projection and native Files/Git readers
  refuse this permission family. No activation or execution.
- Use the stable principal of the authenticated portable device, not
  the serving owner's principal. Store discovery filters the active
  locally hosted Workspace and authorizes each exact branch using
  current AgentPermission::View (user/group membership and existing
  source disclosure restrictions). Ordinary Session membership
  alone is insufficient. Scan up to 512 recent candidate branches
  and return at most 128 authorized targets; bounded discovery is
  not a complete member directory. Reuse the existing idle Agent
  history projection in the same read transaction. Handed-off
  history is readable without asserting local execution placement;
  do not repair or invent a Session execution target.
- Return only display metadata and committed prompt/answer/outcome
  with turn ID, exact head/revision, omitted-turn count and existing
  inspection flag. At most the last 128 turns and 2 MiB serialized
  result; oversized projections refuse rather than replay. No
  system prompt, raw Turn/tool/provider context/credential fields.
  Active or unreconciled owner runs are not live-transcript reads.
  Recheck the persisted remote grant and every returned branch ACL
  before response publication; preserve typed resident denial.
  An Agent-only grant does not permit File/Git or PTY actions.

Actual qualification:
- Store remote_view::tests 6/6: wrong Workspace/branch alias refused;
  legacy Session read membership does not grant Agent view; explicit
  Agent View ACL permits discovery/history; revoking it leaves the
  same branch head and Session membership but denies future discovery,
  read and final publication. Files/Git and Agent-only grants do not
  cross permission families.
- Full locked/offline CLI build passes. Real
  `test_remote_workspace.py --aw target/debug/aw --agents` passes.
  Two ordinary CLI completions against a private fake provider seed
  one original Agent before writer handoff and another private serving
  owner Session. Actual pair/trust, writer handoff, identity
  continuity, device proof, Agent-only grant, HTTP discovery/read and
  target replacement run. The transferred committed prompt/answer
  and head match; unrelated private Session, incorrect Store, branch
  alias, old source and File requests refuse. No system sentinel in
  projection. Exact persisted Agent grant revoked during exclusive
  target maintenance; same live requester sees typed denials for
  discovery and history, unchanged Local Session identity/turns/busy,
  and no additional fake-provider call. Previous Files/Git transport,
  concurrent reads, retained Review, large File and grant lifecycle
  checks also pass in this run.
- Strict all-targets Clippy with -D warnings passes for aw-store,
  aw-surfaces and aw-cli. Final serial AwNet tests 35/35 and
  aw-surfaces library tests 35/35 pass, including the expanded
  typed capability/service downgrade assertions. Reduced native
  workspace,net,surfaces and workspace-only locked/offline builds
  pass with two existing dead-code warnings each. Scoped rustfmt,
  Python AST and diff whitespace checks pass. All inherited work
  retained; 56 changed/untracked files outside reserved UX.

Scope/remaining:
- This qualifies the backend and real HTTP owner API, not a rendered
  native/browser remote Agent document or a live running transcript.
  Member ACL mutation/withdrawal is qualified at the Store boundary;
  real transport positive case is the original author after handoff.
- Next integrate native and browser read-only Agent/member selection
  and exact pinned transcript documents through the existing admitted
  router and reader contracts. Remote target/source/scope/store/
  Session/branch identity and generation must remain pinned; never
  map it to a Local AgentView, change Local composer/draft/caret/PTY
  or add execution delegation. No visual redesign or reserved UX
  access. Then offline/stale/expiry, post-ACK crash/partition and
  remaining PTY custody/platform gates. Original checklist 232/240.

## 19. Native/browser pinned remote Agent documents — 2026-12-10

Signed source checkpoint: backend 9e1c85e300d5d41c2b43397c158b2c2dd570bcc0, native 9f51752a055bc31f48084266bbd73117d80fa919,
browser 56db9cfa473a8fdaa5b86fa94bb26cc20a3be901, consumer fixture 5627f2a9853c473ae1b2c1149b8de4f673658cc6.
These capture §§12–19, previously uncommitted, in the existing main
checkout. The associated documentation follows in this publication batch.
Earlier sections describe their historical uncommitted cuts.

Implementation:
- Native AgentView retains an optional exact remote target/source/scope
  descriptor alongside Store/Session/branch. Old local layouts still
  deserialize; legacy versions reject a smuggled remote descriptor.
  A descriptor grants nothing: the current private catalog must admit its
  target and the original protected read must authorize each refresh.
  Remote discovery is explicit via palette, bounded, asynchronous and
  generation fenced. Use existing read-only Agent cache, renderer, Find,
  viewport and selection machinery; remote never enters Local live mode.
- Browser Agent-only selection is independent of the Files/Git selector.
  The existing pinned Agent controller uses a retained exact remote
  reader and distinct authority lifetime; existing Local and delegated
  readers are unchanged. Remote transcript adapter validates exact
  envelope/identity/allowed display fields and bounded payload. No
  Local activation, delegation or terminal authority. Native remote
  terminal start is refused; the existing Local PTY remains usable.
- Native refresh is 5 s with 15 s request-start freshness, browser
  existing 5 s/15 s bounds; both respect the descriptor expiry on reads.
  Source replacement requires explicit rediscovery and a new document;
  original pin cannot rebind. Denied reads clear protected projection
  and derived state. General transport/offline/expiry UI remains next.

Actual qualification:
- Final full locked/offline CLI build passes. Strict all-targets Clippy
  -D warnings passes for aw-workspace, aw-store, aw-surfaces, aw-git and
  aw-cli. Two existing field-reassignment lints in aw-workspace
  container fixtures fixed without behavioral change. aw-workspace
  suite 76/76; native workspace:: suite 206 passed, 1 existing ignored.
  Browser Agent/Workspace/docking suites 100/100; production Vite
  bundle rebuilt (existing chunk-size warning). Reduced native
  workspace,net,surfaces and workspace-only binaries and net-only
  library checks pass (existing reduced-feature dead-code warnings).
- Real production loopback integration executed successfully:
  PYTHONDONTWRITEBYTECODE=1 python3 examples/sdk-client/test_remote_workspace.py
  --aw target/debug/aw --agents --agent-chrome "$(command -v google-chrome)" --agent-native
  (one command, with process-local installed-font configuration for
  Chrome/Xvfb). Ordinary public pair/trust, writer handoff, device proof,
  separate Agent-only grant, exact HTTP branch history, other-family/
  identity/private history refusal, replacement, exact revoke. Browser
  agent_initial, agent_replacement, agent_revoked pass: actual read-only
  rendering, Find, retained old source denial, fresh pin, denied
  content/Find scrub, original composer DOM/draft/backward selection
  and same Local PTY ID/PID/input lease. Native actual TTY: explicit
  palette discovery, pinned exact layout descriptor, terminal launch
  refusal, refresh, source replacement and exact grant revoke, original
  draft/caret, durable single local Turn and original shell PID/terminal
  ID, clean quit and restored termios. Four private fake-provider calls
  total (two seed Sessions and one Local Session per renderer); no live
  model call, remote submission or public deployment. Existing HTTP
  Files/Git/Review/rematch/lifecycle assertions pass in the same run.
- No new Store schema, dependencies, public service or execution path.
  Current original Workspace checklist remains 232/240: broader
  pending rows require their full acceptance, not partial marks.

Next: offline/stale/expiry presentation, including transport unavailable
vs withdrawn authority vs replaced source, independent pins/Local
custody and bounded freshness. Then post-ACK crash/partition, remaining
PTY custody and deferred platform/other-owner visual gates. The
transport positive Agent case is the original author after writer
handoff; member ACL withdrawal is Store-qualified, not a separate
real remote member render. Running remote transcripts are not enabled.
No concurrent target administration or reserved UX access.


## 20. Offline, stale snapshot and known expiry — scoped continuation

- Browser Files/Git/Review: followers and pins retain their admitted target,
  exact source/scope and grant deadline. A 503 hides the failed read; an
  explicit retry uses the same binding. Source replacement, scope change,
  read denial and elapsed grant deadline block that binding. Browser 401
  still belongs to the original browser session. Discovery on reconnect
  does not select a replacement or fall back to Local.
- Browser requests and cached data are bounded from request start (15 s,
  also capped by grant expiry). Suspension clears protected listings, titles,
  search/selection and editor data; late replies cannot republish. The timer
  does not issue network reads. Native Files use a conservative 15 s window
  from the first request in each scope lifetime. An explicit retry uses the
  original private reader with a new worker epoch, not a new device proof.
  Native Files and Git/Review retire expired grants even when no read returns.
- Real Chrome (`examples/sdk-client/test_remote_workspace.py --aw
  target/debug/aw --chrome PATH`): paused disposable peer → HTTP 503 and
  hidden File; resumed same process → exact File and original immutable Review
  readable. Replacement required a new selection, revoke denied the new pin.
  Local draft, backward selection, Session, shell PID and input lease survived.
  A separate real 16 s grant expired with a successful File response held in
  Chrome: no late plaintext, no retry on that pin, Local File still readable.
- The initial pause exposed a resident exit on interrupted UDP receive. Retry
  `Interrupted` within the original rendezvous deadline/registration, before
  the protected read. No application request replay or change to authority.
- Real native (`--native --native-expiry`): stale File hidden before grant
  expiry; explicit exact refresh restored it. A separate refresh during peer
  suspension reported unavailable; after resume it read the same File. At
  the 100 s grant deadline the File was hidden without a read; both retained
  Reviews refused refresh. Independent Local File, durable Session/Turn,
  draft/caret and original shell survived. A dormant File's freshness timer
  no longer overwrites feedback in the active Git Review.
- Checks: locked/offline CLI build; Workspace 206 passed, one existing ignore;
  AwNet 35/35 serial with fixture process `umask 077` and isolated Git config;
  Node Agent/docking/Workspace 101/101. After the final notice fix, native
  Files 12/12, real native fixture, strict `aw-cli --all-targets` Clippy and
  reduced `workspace,net,surfaces` / `workspace` checks passed. Reduced builds
  retain existing dead-code warnings. No schema or transport protocol change.

### Native Git and retained Review

- Inventory and Review reads use the same 15 s freshness window from request
  submission, capped by the grant deadline. A timed-out ticket cannot publish.
  Stale or unavailable views lose rows, filters, patch text, Find and selection
  data. Refresh uses the original private reader. An immutable Review rereads
  its owner-issued ID and checks a digest of the displayed projection; it does
  not rebuild the diff from the current worktree. Saved Git labels are generic.
- A denial or changed scope retires that exact admission/scope; a changed
  source also retires its sibling worktrees. Neither case admits another source
  on refresh. Local Git remains independent; the timer performs no reads.
- Real two-node native fixture (`--native` and `--native --native-expiry`):
  pausing the serving peer hid the failed inventory and patch; resuming that
  process and refreshing restored the inventory and the *old* patch despite a
  changed worktree. A stale pin also recovered on its original ID. Replacing
  the serving owner produced `source changed` on both old Reviews. An explicit
  new selection showed the new diff; revoking its grant produced denial. In the
  separate 130 s grant run, both retained Reviews reported expiry. The Local
  File, Session/Turn, draft/caret and shell remained independent; no index write.
- Locked/offline Workspace tests: 206 passed, one existing ignore. After the
  final reconciliation change, Git tests 14/14, strict `aw-cli --all-targets`
  Clippy and both reduced-feature checks passed. The Git regression holds a
  successful reply across a deadline and a new ticket; it also checks a
  same-ID/different-projection refusal and no implicit reread on layout change.

### Remote Agent pins: outage, stale transcript and grant expiry

- Native and browser pins refresh healthy visible branches at the existing 5 s
  interval. Pending reads and cached transcripts have a 15 s window from
  submission, capped by the admitted grant deadline. A failed read or stale
  pin stops automatic retry. Explicit refresh rechecks the original target,
  source, scope, Store, Session and branch; it never opens a Local reader.
- Unavailable and stale views lose their transcript, title, Find and selection
  data. A failed branch read clears its matching discovery listing. A typed
  source/scope change retires affected remote pins; branch denial retires that
  exact resource rather than every Agent in the Workspace. Known grant expiry
  blocks the old pin without waiting for another read. Browser-session loss
  remains distinct from a denied remote read.
- `examples/sdk-client/test_remote_workspace.py --aw target/debug/aw --agents
  --agent-chrome PATH --agent-native`: pausing the disposable serving process
  hid the transcript; resuming the same process and explicitly refreshing
  restored the exact branch. Replacing the owner required a new pin; revoking
  the new grant denied it. The original Local Session/Turn, draft/caret and
  shell PID survived; Chrome also checked the original input lease.
- Original `--agent-expiry` run: separate real 60 s grants. Both dormant
  pins aged out before grant expiry and recovered on explicit refresh. At the
  known deadline both clients hid the transcript. Releasing a successful
  response held in Chrome did not restore it or re-enable refresh. One native
  repeat using 12 s serving registrations got a read refusal before the grant
  deadline. The expiry fixture now keeps the serving registration valid for
  90 s across the intentional idle interval; the requester still times out in
  4 s. No production timeout or authority check was relaxed.
- Checks: locked/offline CLI build, Workspace 206 passed (one existing ignore),
  native Agent views 12/12, browser Agent/Workspace/docking controllers 107/107,
  strict all-targets `aw-cli` Clippy, both reduced-feature builds, embedded Vite
  bundle. No schema, grant protocol, live provider or public service change.
- **Scope:** committed Agent branch reads, not remote execution, a running
  transcript or a separate remote member-withdrawal renderer. See the
  [Workspace checklist](TODO.md) for §10.2.2 partition and PTY custody.

The longer native browse-and-filter journey missed the stale snapshot
before the 60 s deadline on a later run. With 80 s fixture grants, native
and Chrome both demonstrated stale → explicit refresh → expired. The held
Chrome reply did not restore access. Production freshness, grant checks
and transport timeouts are unchanged.

## 21. Distinct member withdrawal

The [two-node Chrome fixture](../../../examples/sdk-client/README.md#qualify-the-production-protected-remote-workspace)
with `--member-store` passed. A second SDK author journaled a Turn before
signed writer handoff. Session read membership survived import, but the
device user could neither discover nor read the branch (403). Granting
only its Agent View let Chrome pin the original Turn. Withdrawing View
left the same Session membership, head and device grant; fresh discovery
omitted the branch and its exact read returned 403 `read_denied`. The
independent author's original transcript remained readable.

ACL maintenance used the Store owner **between** target processes. Source
rotation retired both old pins on one refusal, not a second refresh of an
already disabled tab. Chrome scrubbed the member prompt and answer, then
explicitly reopened the surviving author. Local Session, draft/selection,
shell PID and lease survived. Separate device-grant revoke still denied
the author. No uninterrupted target administration.

**Linux follow-up:** adding `--agent-native` to the Chrome member check
passed on the same two loopback nodes. With a separate native device
grant, the member opened the second author's exact branch. Withdrawing
only its View between owners left that grant and Session membership
intact. Refresh cleared the old pin on source change; fresh discovery
returned just the original author. Explicit device revocation then
denied that author. Local draft, File pin and shell PID survived. Chrome
also refreshed the same Local file request after the remote denial.
