# Web owner protocols

## Current local-single-user web mode

**Standalone local mode uses the `LocalWeb` authority.** The server verifies
the owner principal, not the connecting client. No pairing code or cookie
is required. Host, Origin and Fetch Metadata checks still apply. On a network
bind, every client that can reach the listener has the same owner access,
including Settings and enabled tools.

Local web can start before inference is configured. A revoked control-plane-only placeholder account lets the application expose Settings/session metadata without becoming selectable for model execution. `GET /api/settings` plus idle-gated strict Settings mutations manage secret-free provider/profile/model metadata and the shared UI preferences. Saving Settings performs validation/registration only and never dispatches inference. The first prompt after a valid default profile/model creates the real durable Session lazily.

LocalWeb and explicitly trusted HTTPS owners accept API keys only through strict JSON POSTs:
- `/api/settings/profile`: `auth: "key"` with write-only `api_key`,
  `"keep"` for the same saved name/API/address, `"environment"` with
  `api_key_env`, or `"none"`. Legacy clients cannot clear a stored key
  by omitting `auth`. Config holds an opaque generation; the Settings
  view returns `stored_key` and `credential_available`, not the key or ID.
- `/api/settings/catalog`: explicit fresh catalog request for a draft.
  Same credential rules. Normal discovery policy applies; no profile or
  credential is saved, no prompt is sent, no models are granted.

Local UI settings include ordered status fields, inline/fullscreen preference, editor/output padding, autocomplete maximum, performance/TTFT/waterfall display, visible thinking activity and tool-call details. Hidden thinking is a presentation label only; provider-private continuation/reasoning remains private. Pairing/logout semantics for shared/paired modes are not weakened by this path.

Current embedded static assets additionally include `/settings.js` and `/workspace-sidebars.js`; the current local workspace shell is described in [BROWSER-WORKSPACE.md](BROWSER-WORKSPACE.md).

The paired route contract below retains one authenticated principal and one active Agent. Ordinary LocalWeb uses the distinct authority described above. Read-only Agent tabs project authorized history independently; they do not add execution owners or remote multi-user authentication.

**Mode distinction:** the new [team gateway](TEAM-PROTOCOL.md) authenticates a named participant before dispatching to their private instance of this API. The earlier single-owner sections below do not grant team participants Unix authority, tools or human workspace surfaces.

## Owner, pairing and data scope

[`aw web`](CLI.md#51-aw-web) defaults to `127.0.0.1:8787` and `--web-mode auto`.
Auto chooses LocalWeb only on loopback. Explicit `local` selects LocalWeb on
any bind and warns on non-loopback. Explicit `paired` selects the paired
browser principal even on loopback.
The selected authority applies to **all** connections, including those arriving
via loopback on a wildcard listener. Paired browsers get no local Settings,
private OAuth credentials or implicit Files/Git grants. Without a configured model the
browser can pair, but the placeholder account is revoked.

For HTTP, browser origins and listener scope are independent:
- Omitted or `auto`: the accepted destination IP and bound port, plus
  `localhost` on loopback connections. Network listeners also recognize the
  OS hostname and Unix system hosts aliases for the exact non-loopback
  destination IP. Snapshot names at startup; ignore unavailable, non-root,
  group/world-writable or oversized (>256 KiB) hosts files. Never consult DNS,
  a vendor daemon or client forwarding headers.
- Repeated `--web-browser-origin` pins exact HTTP origins; including `auto`
  adds the defaults. Resolve `:0` only after bind. The team gateway retains
  its separate numeric-loopback policy.
- Exactly one Host must match. An absolute request authority and any Origin
  must match that same site, not merely another accepted name. JSON mutations
  require Origin. Cookie names and token verification are scoped to the matched
  authority. Aliases neither duplicate a one-use pairing code nor extend grants,
  expiry or global logout.

Temporary paired modes retain exact Host/Origin and cross-site Fetch Metadata boundaries, JSON mutations, bounded body, one-use 256-bit random pairing code, hashed code/cookie, short pairing TTL, bounded attempts, HttpOnly SameSite=Strict host cookie, private embedded no-store/CSP assets are retained. Cookie/code are memory-only and never included in the database or snapshots. Fresh owner/restart needs a new pairing code; durable conversation can be selected via `--session-id BROWSER_SESSION_ID`.

HTTP is unencrypted, its cookie lacks Secure, and browsers do not isolate cookies by port. Use only a trusted network or a secure tunnel. Pairing is not safe public hosting or multi-user isolation. Authenticated actor is `browser:paired`, not the Unix launcher; CLI-owned sessions require explicit native SDK membership and are not silently exposed.

For paired access, owner startup chooses endpoints, roots and system instructions. The browser only selects permitted opaque account/model choices and authorized saved-session controls. No key/env/endpoint/actor/payer/tool-root upload fields exist. A selected stored history must match current root/instructions/destination policy. No credentials, grants, tools or shared profiles are restored from SQLite.

### Trusted owner pairing

- Standalone `--web-mode trusted` serves TLS directly on the chosen socket.
  One exact HTTPS authority; no HTTP, alternate names or forwarded headers.
  The browser still passes Host, Origin, Fetch Metadata, JSON and cookie checks.
- Optional `--web-tailscale-cert` replaces the manual PEM pair. Only this
  launch setting (explicit or saved on the host) runs the system Tailscale
  CLI, never the act of saving it. Use peer-free status, require
  the local node's own DNS name in its certificate domains, bind before
  requesting a certificate, and read both PEM blocks through a bounded pipe.
  No request-driven issuance, shell, PATH search, forwarded credentials,
  Tailscale Serve/Funnel or changes to pairing authority.
- Private Unix owner, not `browser:paired`. The page marks this mode before
  login. POST `/api/pair` requires the one-use code and `"trust": true`.
  Optional `name` (1–64 printable characters). Up to four profiles, each with
  a distinct `__Host-` Secure, HttpOnly, SameSite=Strict cookie, path `/`.
  These are bearer credentials, not hardware identities.
- Private `trusted-browser-v1.json` beside the owner database holds the scope
  digest and each profile's random public ID, name, cookie digest, issue and
  last-active times. Accept the original single credential without extending
  it. Bind to the HTTPS authority, Unix UID, Store identity/restore generation,
  directory, launch selectors, workspace and tool choices. No cookie value in
  SQLite or browser JS. Expiry is fixed at 30 days per profile. Malformed or
  mismatched active state fails closed. Do not copy or restore browser grants.
- GET `/api/browser/devices`: trusted owner only. Returns `devices` with opaque
  string `id`, `name`, `current`, `last_active` and `expires` (Unix seconds),
  plus `limit` and nullable `invite_id`. Last activity is approximate, based
  on authenticated requests and saved at most once per minute per profile.
  POST the same path with `action` (`rename` with `name`, or `revoke`) and `id`.
- POST `/api/browser/invite` with `{"trust":true}` for a one-use code and
  public `invite_id`. Only the newest invitation works, for at most five
  minutes and only while its issuer remains trusted. POST the same fields
  (`trust`, `invite_id`) to `/api/browser/invite/revoke` to cancel that code.
  Invitations are never persisted. SSE `devices_changed` signals a reread.
- POST `/api/logout` forgets the requesting profile. Publish revocation before
  confirming it. The profile's streams expire; other profiles remain active.
  After the last logout, restart to pair again. `--web-reset-trust` on a
  trusted start revokes **all** profiles. Other modes neither consume nor
  issue trusted credentials.

### Supervised first pairing (Linux)

The [user unit](CLI.md#background-web-service-linux) runs the same standalone
web owner. Readiness sends systemd the actual primary URL, never a code.
The supervised entry point requires saved defaults and a notification socket;
ordinary launches ignore that socket.

For first pairing only, the service binds the private Unix socket
`$XDG_RUNTIME_DIR/abird/aw/web-service/pair.sock`. Both sides check the peer UID.
The host CLI asks for a new code; the existing pairing lock replaces the initial
digest and starts the five-minute deadline. The service does not print the code
or write it to disk. Successful pairing closes issuance for this server lifetime.
No endpoint for unpaired local Settings or restored trusted browsers, no Agent
RPC, no extra TCP listener and no change to HTTP authentication.

## Routes

Existing routes remain: GET `/`, embedded `/app.js` `/model.js` `/style.css`, `/healthz`; POST `/api/pair`; GET `/api/accounts`, `/api/session`, `/api/events`; POST `/api/prompts`, `/api/cancel`, `/api/reset`, `/api/acknowledge`, `/api/logout`.

New authenticated routes:

| Route | Request / result |
|---|---|
| GET `/api/sessions` | Exact `store_id`, owner `source_epoch` and bounded authorized Session/branch descriptors, including before the active Agent is saved. No stored system prompt/fingerprint configuration. |
| POST `/api/agent-view` | Exact `{store_id, source_epoch, session_id, branch_id}`; authorized public transcript with decimal-string branch revision and a 15-second freshness bound. Never activates a Session. |
| GET `/api/branches` | Current session's branch ID/name/head/revision/active-run descriptors. |
| GET `/api/tree` | Current permitted immutable nodes and branches; viewing never executes tools. |
| GET `/api/usage` | Native stored invocation receipts filtered to the current actor, no fabricated money/zero for unknown usage. |
| GET `/api/export` | Bounded idle JSONL tree download, not a server-filesystem path chosen by the browser. |
| POST `/api/session/open` | `{expected_revision, session_id, branch}`; current execution/disclosure binding must match. |
| POST `/api/fork` | `{expected_revision, name, at_node?}`; root/finished/checkpoint only, then switch the active projection. |
| POST `/api/checkpoint` | `{expected_revision, summary}`; human-authored context projection, no model call. |

Persistent prompt body:

```json
{"request_id":"client-chosen-id","expected_revision":4,"session_id":"s_…","branch_id":"b_…","prompt":"Continue","account_id":"allowed-account","model":"allowed-model"}
```

Account/model are optional only together (defaultownerselection); session/branch are required exactly when persisted. Unknown fields are rejected. `--state-memory-only` retains the memory protocol without saved IDs. Accepted response: `202 {run_id, revision, state}` where state is accepted, settled or interrupted. IDs are scoped to authenticated actor and exact fingerprint. Existing receipts are looked up before active-view revision checks so a retry cannot cause a new paid call after reset/restart. Requests that omitted account/model bind the resolved defaults; changed defaults can produce an explicit fingerprint conflict rather than a new execution. They are not globally valid outside the owning store.

New prompt receipt is durable before202, then `journal.begin` links exact native run before inference. Its final native settlement updates the same receipt transactionally. Preflight-rejected receipts settle without a native call. Restart recovers unfinished receipts conservatively; no auto-resubmit. A background persistence failure blocks continued prompts and requires reload/recovery. Source-level ID/hash fields are not proof of externally verified billing.

## Snapshots and views

Existing snapshot fields remain (instance, sequence, revision, turns, pending, identity/accounts, tools, tool_host, needs_reconciliation). Added `saved` has session_id, branch_id, branch_name, head, branch_revision, title and imported; `context_checkpoint` identifies explicit shortened context. No stored credential references or provider continuation are serialized.

`sequence` and view `revision` are process/view state. `branch_revision` is persisted and checked by the journal. Restoring creates a new owner instance, while deduplication receipts survive. SSE subscribes before snapshot/high-water and on lag supplies a fresh snapshot, not a complete event-replay log. At most eight current event views remain. Current account choices and actual grants are revalidated; observation confers no execution rights.

This first owner has one active view shared by browser tabs. A tab receiving another active target while it has unsent text retains that text and disables Send until the user explicitly accepts/discards retargeting. This prevents silent accidental disclosure; it is not shared-draft multiplayer or independent tab-group cursors. Unsent editor drafts are not saved across browser close.

A local, explicit branch change exchanges private composer drafts only
after the selected owner and exact target match the acknowledged view.
Inactive drafts are bounded tab memory keyed by Store, owner lifetime,
Session and branch. No draft text, file or caret is part of the activation
request. Remote selection events never perform the exchange; an existing
destination draft needs explicit recovery if the writer changed elsewhere.

## Read-only Agent view authority

The owner retains one Store for saved and unsaved browsing, activation and later
Session creation. Reads use the strict exact-ID branch reader and do not open a
State directory, initialize persistence, create a SessionHandle, enter the Agent
queue or journal an effect. Memory-only owners return an empty Store catalog.
The owner lifetime is distinct from branch revision and is stable across active
Agent selection; stale lifetimes and mismatched Stores are refused.

`/api/sessions` includes presentation metadata, not activation authority:
- `automation` groups sessions by recorded origin, never by title.
- `fork_parents` maps branch IDs to navigation parents. A delegated session's
  `parent` (session ID, branch ID and state) requires both sessions and the
  parent branch in the authorized catalog.
- `rules` is available only to a standalone local or trusted owner with
  settings and schedules enabled. Unavailable or absent differs from an
  empty list. Summaries expose name, pipeline, binding, interval, overlap,
  next due time (Unix ms), paused flag and last occurrence state. No input,
  rule credentials, execution or schedule mutation is exposed.

Host/origin/transport authentication remains necessary. Every read separately
checks the trusted actor's current Store/Session/branch authority and local
execution target, including unchanged heads. The reader rejects active or
unreconciled runs; inspectable uncertain history remains visibly marked.
Native and browser projections remove invocation receipts and provider-private
context. The browser endpoint has four blocking-read slots and refuses
oversized public transcripts rather than silently truncating history.

Read-only descriptors are memory-only. Closing a tab fences delayed replies;
logout, source replacement, denied refresh and freshness expiry clear its
protected content and derived Find/selection state. Current Agent selection and
unsent drafts remain independent. See [browser views](BROWSER-WORKSPACE.md) and
the [implementation checklist](../plans/workspace-views/TODO.md).

## Management and recovery semantics

Reset/new creates another saved session; previous tree, native receipts and unresolved hazards stay. In `--state-memory-only`, reset remains ephemeral but still cannot dismiss in-memory effect uncertainty. Acknowledgement requires explicit confirmation and is audit-journaled. Import review remains visible in imported provenance even after its gate is cleared.

A conversation fork does not copy/restore the workspace. Checkpoint changes only future context, while prior nodes remain exportable. Neither operation gives the caller another person's account or turns source text into a grant. Switching the current view does not alter running tools; mutations require idle owner plus expected view revision.

Browser closure disconnects the view; it does not kill server-held work. Owner stop requests cooperative cancellation; unfinished work is recovered on the next exclusive open. One physical state directory can have only one aw process owner. Stop/restart or use that owner rather than a second CLI reader. Separate stores are independent and do not coordinate effects.

## Output and validation limits

Labels use text nodes; transcripts and context cards use sanitized Markdown rendering with raw HTML disabled and inert media references. Exported content may still contain sensitive user/tool text: explicit export confirmation warns about it. No automatic browser key vault, endpoint proxy, HTML execution, user-supplied path, or current history secrecy guarantee against a compromised same-UID host is added.

Run the shared product gate in [Build status](BUILD-STATUS.md). Record actual Rust-owner HTTP, SQLite, production-bundle and real-browser results against their exact commits in the plan TODO. Pure model tests and mocked transport do not establish native-owner/browser acceptance or live provider/OAuth use. See [State](STATE.md).


## Phase 4 integration note

The optional native workspace uses the same current account/tool grants and persistent owner described above. The underlying Phase3 SQLite schema and browser account/transport behavior are unchanged. Human file views and layout changes do not enter provider context, start another loop, restore credentials from history or grant permission. Source0.5.0 adds a separate pure layout SDK and native rendering; no new remote hosting, browser key store, inference delegation, Git or embedded PTY is implied. See [WORKSPACE.md](WORKSPACE.md) and [BUILD-STATUS.md](BUILD-STATUS.md).


## Phase 5 native-service boundary

Source package0.6.0 adds native Git/PTY resources only. This browser owner exposes no new Git mutation, PTY launch/input, browser-workspace or multi-user route. Do not infer a remote shell API from a compiled Rust service crate. Its paired principal, per-prompt account selection, current credentials and durable-session authorization retain the existing behavior. A future shared browser workspace must add explicit per-resource control and authenticated transport rather than forwarding native descriptors blindly.

## Phase 6 / package 0.7.0 — optional human workspace protocol

Earlier protocol sections describe the existing conversation endpoint behavior. The Host/Origin/cookie/JSON rules and one paired principal remain; this is not an exposed multi-user/remote API. Additional routes are available in the binary:

| Route | Current source contract |
|---|---|
| `GET /workspace.js`, `/workspace-model.js`, `/workspace.css` | Embedded static code, no secrets or runtime model state. Browser imports on workspace entry. |
| `GET /api/workspace` | Authenticated capabilities; `{enabled:false}` when owner did not grant surfaces. |
| `POST /api/workspace/action` | Authenticated JSON matching `aw_surfaces::Command`, tagged `op`, unknown fields rejected. Owner surface grant required. |

The trusted startup flags are --web-workspace, --web-allow-terminals and repeated --web-site LABEL=HTTPS_URL. They are not browser fields. Surface commands never accept arbitrary owner root, Git arguments, program/environment, account, credential, actor or server-fetch destination.

Action operations: `capabilities`; `files`/`file` with root-relative path; `git_list` with known context and mode; `git_open` with cached item ID; `review` with review ID; `review_feedback` with row and comment; `terminals`; `terminal_start` with request ID, known context, confirmation and dimensions; `terminal_claim`/`release`; `terminal_screen`; `terminal_input`; `terminal_resize`; `terminal_stop`; `terminal_forget` for exited resources. Inspect the actual tagged enum in [contract source](../../crates/aw-surfaces/src/contract.rs) for exact required fields.

```json
{"op":"git_list","context":"root","mode":"changes"}
```

```json
{"op":"terminal_start","request_id":"example-once","context":"root","confirmed":true,"rows":24,"cols":80}
```

```json
{"op":"terminal_input","terminal_id":"returned-id","client_id":"this-tab-id","lease":"returned-lease","sequence":1,"input":{"kind":"key","key":"Enter"}}
```

Unknown command/extra fields are 400; missing grant 403; stale handles/lease/sequence 409; bounded-capacity overflow 413; busy worker pool 429; unavailable service 503. Authentication failure remains 401. A response/queued-input receipt is not evidence of completed OS side effects. Model prompt deduplication remains the existing durable store protocol; surface launch/input receipts last only while this owner lives.

Scoped browser reads use an additive strict wrapper:

```json
{"op":"view","source_id":"OWNER_SOURCE","scope_id":"OPAQUE_SCOPE","request":{"op":"file","path":"src/main.rs"}}
```

`GET /api/workspace` retains its `{enabled, instance, capabilities}` shape;
`capabilities.source_id` and `capabilities.view_root` identify the exact
SurfaceHost lifetime and granted launch scope. A scoped reply is exactly
`{source_id, scope_id, result}`. The nested read-only request supports `files`,
`file_search`, `file`, `git_list` (mode), `git_open` (inventory_id and item_id)
and `review` (review_id); it cannot wrap terminal, feedback or mutation commands.
Git inventory and Review identity remain bound to the originating scope.
Selecting a verified existing worktree yields a new Git-only scope, leaving
Files and the Agent unchanged. The legacy `root` alias is not a scoped grant.

`git_snapshots: true` alongside `capabilities` enables local owner-only
`POST /api/workspace/git-snapshot`. Strict body `{source_id,scope_id,request}`;
same exact reply envelope and budgets as scoped reads. Not a remote, delegated
or general Workspace command. Nested `request.op`:

- `snapshot_head` or `snapshot_branch` (`inventory_id,item_id`) pins HEAD or a
  verified listed branch. A changed branch inventory requires refresh.
- `snapshot_commit` (`snapshot_id,commit`, full hex ancestor of the observed tip)
  and `snapshot_latest` (`snapshot_id`) open independent pins. All opens return
  `kind:snapshot`, opaque ID, commit, tip, display reference/root, read-only
  flag and recent ID/subject pairs or null. The host retains 32 handles by
  source and checkout scope; reopen expired handles (409).
- `snapshot_tree` and `snapshot_blob` take `snapshot_id,path` (relative UTF-8;
  empty only for the root listing). Replies repeat ID, commit and path.
  Trees report immediate entries, incomplete listings and `moved` relative to
  the pinned tip (null if unknown); blobs return read-only text. See
  [Git limits](GIT.md#phase-6-web-integration).
- `snapshot_file_search` takes `snapshot_id,query,page` for regular filenames
  and paths through the pinned tree. Nonblank literal query, at most 256
  UTF-8 bytes, no controls, bidi overrides or isolates. The `kind:file_search`
  reply repeats handle, commit, query and zero-based page, with `paths` (up
  to 40 exact relative paths), `more` and `incomplete` for omitted unsupported
  names. Open with `snapshot_blob` on the same handle.
- `snapshot_commits` takes `snapshot_id,page` for the log through the pinned
  commit. Optional `query` searches literal messages and ID prefixes (7+ hex)
  before paging. Up to 256 UTF-8 bytes; no controls, bidi overrides, isolates
  or whitespace-only queries. Omit or pass an empty string for the full log.
  The `kind:commits` reply repeats handle, commit, nonempty query and zero-based
  page, with `more` and up to 40 entries (full ID, subject, committer date).
  No new handle or change to reachability.
- `snapshot_history` takes `snapshot_id,path,page` for a regular file in the
  pinned tree. The reply repeats handle, commit, path and zero-based page,
  with `kind:history`, `more` and up to 40 exact-path entries (commit, subject,
  committer date and A/M/D/T status). History conveys no new blob authority.
- `snapshot_overview` takes `snapshot_id,commit,page` for a full commit ID
  reachable from the pin. The read-only `kind:overview` reply repeats handle,
  commit and zero-based page, with `parent`, `merge`, `page_size` (100), `total`
  and `entries` (A/M/D/T status and path). Non-regular or unsupported names
  have a null path and display-only label. Single-commit overviews include
  `details:{author,committer,message}`. Each identity is `{name,email,timestamp,
  offset}` (display text, Unix seconds, original `±HHMM` offset) or null.
  Message is the complete UTF-8 text (up to 512 KiB, no NUL), empty for an
  empty message or null if unavailable. No blob bytes or new handle.
- `snapshot_change` takes `snapshot_id,commit,path` for a full commit ID
  reachable from the pin. The owner resolves the first parent. The read-only
  `kind:change` reply repeats handle, commit and path, with `parent` (null for
  a root), `merge`, and `before` and `after` versions. Each is `{text,executable}`
  or null for no file. Missing objects, unsupported files and unchanged paths
  fail the read rather than fabricating an empty side.
- For an explicit tree comparison, `snapshot_overview` and `snapshot_change`
  also accept `base:{snapshot_id,commit}`. The top-level pair is the target.
  Both handles must belong to the same source and checkout scope. Every page
  and file read checks each distinct full commit against its own retained tip.
  The reply echoes `base` instead of `parent` and `merge`. No single-commit
  details or new handle.
- `snapshot_commit_blob` takes `snapshot_id,commit,path` and returns a blob
  with the same handle and the requested exact commit. It checks reachability
  from the retained tip as for `snapshot_commit`, without allocating a new
  handle. Comparing to another open snapshot uses `snapshot_blob` with that
  snapshot's own handle in the same source and scope.

Before the first message, an owner browser can receive `draft_scope` alongside
`capabilities`. It equals `view_root.id` only for the live local execution
directory and tool root. Optional `expected_draft_scope` on `POST /api/prompts`
is a precondition, not a path, target selector or tool grant. After receipt
lookup, admission rechecks the unsaved target and directory identity before
Session creation. A mismatch returns 409 without submitting.

On Linux, `file_activity: true` advertises the owner's local launch scope.
POST `/api/workspace/files` accepts `source_id`, `scope_id`, `instance`,
`expected_revision`, the current `session_id` and `branch_id` if saved, and
`changes` (boolean). No caller paths. Owner authorization, root and selection
are rechecked before returning `actor`, `rows`, `git` and `incomplete`.
A stale binding returns 409. No remote, transferred or imported projection.

- Web prompt drives retain metadata for up to 128 resolved paths in memory:
  the last 32 successful direct native `ls`, `read`, `edit` or `write` calls
  per path with turn, call and time. Mutations retain SHA-256 versions of already available
  pre/post bytes, never file contents. A blind write supplies no preimage.
  No new tool read, journal field or history reconstruction.
- `changes: false` returns touches without reading content or running Git.
  `true` checks up to 32 current versions through the human Files grant
  and joins up to 512 launch checkout status entries (1 MiB of paths)
  without replacing any retained Git inventory. Only an unbroken change
  with a known base and matching live result counts as `changed`.
  Missing evidence is `unverified`; other paths are `other`. Git failure
  does not discard observed edits.

POST `/api/workspace/file-history` takes `{target, path}`. The target uses
the same owner and selection fields as `/api/workspace/files` without
`changes`. The owner rechecks the exact human File read and rejects a
changed selection or concurrent observation. The response includes the
current SHA-256, aggregate status, ordered events and omission flags,
not file bytes. Each mutation has its own observed endpoints, independent
of the aggregate baseline. Eviction does not reset that baseline.

The browser displays replacement pairs only from a unique matching
successful local tool record in the selected turn. No reconstruction
from Git, arbitrary transcript text or later file contents. The inspector
does not grant access to a missing, remote or delegated file.

Eligible scoped File reads include `result.file_sha256` over the complete
UTF-8 text. **Ask about…** sends a normal private text prompt with explicit
account/model and an optional `reviewed_file` precondition: `source_id`,
`scope_id`, relative `path`, `sha256` and half-open UTF-8 byte offsets
`start`, `end`. The owner checks the execution binding, rereads the exact
scoped file and compares both the whole version and the prompt’s final
bytes before admission. No server-side path expansion, separate upload,
tool grant or change to the stored Input. A stale review cannot send.
After uncertain submission the browser inspects the original receipt
rather than keeping a replayable excerpt.

Scoped failures preserve status and `error`, with stable `code` plus bounded
request `source_id`/`scope_id` when valid. `source_changed` clears that source's
browser views; `scope_denied` clears the confirmed invalid scope; `read_denied`
clears only the failed resource. `refresh_required` identifies expired/stale
inventory or Review handles. Browser code never installs a grant from error
metadata. Exact root/repository binding is rechecked on every read, including
refresh; retained File/Diff snapshots do not inherit the separate Agent-reader
membership expiry rule.

Four admitted blocking workers share one resource operation queue. Authority is rechecked after queue acquisition and data rechecked before disclosure. Logout/expiry shuts the surface host and requests terminal termination; a previously admitted operation can still have completed effects. No raw PTY WebSocket or viewer-supplied filesystem service is added.

When enabled, CSP adds exact configured `frame-src` origins and permits dynamically computed style attributes; `script-src` and `connect-src` stay same-origin, and top-level framing stays denied. Embedded page sandbox/Permissions Policy/no-referrer rules are in [BROWSER-WORKSPACE](BROWSER-WORKSPACE.md). No arbitrary CORS override, query-token URL, forwarded provider key or browser localStorage credential store is introduced.

Current browser terminal claims are cooperative per-client control within one authenticated principal, not identity isolation against hostile same-origin code. Cross-principal terminal ownership and end-to-end personal-device inference require later separate contracts.


## Phase 7 shared-owner integration

The new `aw agent --server-socket PATH` explicitly starts a Linux same-UID native owner. Add `--web-serve` to attach the paired HTTP API to that same Agent/store (loopback by default). In this opt-in mode the configured actor is the verified Unix user, and the printed pairing warning states that a paired browser receives that owner role. Standalone network `aw web` uses `browser:paired`; loopback-only `aw web` uses LocalWeb. Neither opens a native socket.

The existing routes and browser source are preserved. Session open/fork/new/checkpoint still change one common active projection; other views rely on revision/saved-target checks and draft retarget guards. Native `Inspect` is read-only and does not change the browser selection. Native commands do not bypass browser cookies: they enter through a separately peer-validated Unix transport and internal authority context. No HTTP header can select that native context.

Browser logout/expiry still revoke HTTP observation and clean up browser terminal surfaces. Only in shared-owner mode they do not cancel the common agent or stop native peers. The owner itself controls lifetime. This refinement is explicit; the prior standalone web cancellation behavior remains. Pairing remains one use and re-pairing requires owner restart.

Authentication is now rechecked after waiting for the mutation/admission locks, including view changes and inspection acknowledgement. This closes a stale-browser-permission window; it is not evidence of a security audit. Request receipts/result metadata are shared with the native control path under the same principal, not a second usage or history ledger.

[Local protocol](LOCAL-PROTOCOL.md) · [Owner lifecycle](LOCAL-OWNER.md).

## Phase 9 / 0.10.0 — explicit named-participant gateway

`aw team serve` is a new, separately selected owner mode. Prior `aw web` and Unix `aw agent --web-serve` roles are unchanged. Team cookies independently select `internal:<realm>:<id>` controllers with owned-only histories and explicit account/model grants. Each participant has a different active session/branch; same-user browser tabs still share that user's controller. Tools and human workspace surfaces are not granted.

The existing JSON routes are reused behind the authenticated gateway; `GET /api/team/me` adds current identity metadata only. No actor/user selector, provider key, account administration, public directory or conversation-sharing API exists. Logout affects that participant; semantic host-config changes stop the whole team owner. The same-origin numeric-loopback, cookie limitations, snapshot/deduplication and immutable journal rules remain.

See the exact [team protocol](TEAM-PROTOCOL.md), [identity/lifecycle contract](TEAM-IDENTITY.md) and [build boundary](BUILD-STATUS.md). Gateway authority tests run in the product gate; executed commits and remaining runtime gates belong in the plan TODO.

## Planned context-flow UI/API

No summary-generation or context-import route is added by this design amendment. Future prepare/summarize/preview/apply requests use the authenticated participant's source/target permissions and current account. Independent source snapshot and target revision checks prevent navigation races from changing the input or destination. See [CONTEXT-FLOW](CONTEXT-FLOW.md); existing `/api/checkpoint` remains a human-authored context cut.

## Phase 10 / 0.11.0 — explicit summaries and read-only sources

Retain Host/Origin/cookie/body and participant/controller checks. The lazy module GET `/context-flow.js` is static code, not private data. Authenticated APIs:

| Route | Source behavior |
|---|---|
| POST `/api/context/action` | `{expected_revision, command}` where command is `aw::context_flow::Command`; unknown fields rejected. Reads do not dispatch a provider. Mutations compare idle view revision; destination head checks happen in the store. |
| POST `/api/context/cancel` | `{request_id}`; cancels only the matching summary operation. |
| GET `/api/context/recipients` | Current configured principal/label choices for a source-owner grant, not grants themselves. |
| GET `/api/context/recovery` | Current revision/busy status only, no denied source/body; permits an explicit fresh private conversation through normal reset. |

Generate is an explicit confirmed account/model action that starts a tool-free SDK operation and returns202. The same accepted ID/body is lookup-only, not a second model call. Poll with `operation`; apply has a separate request ID and immutable artifact. `application` recovers a previously committed result without moving views or reexecuting. No account or output fallback exists.

Snapshots add `context_blocks`, in projection order. Source-derived output stays buffered until final authorization/journal checks. Before snapshots/events/candidate retrieval, current dependencies are rechecked. A denied session yields403 and SSE `context_revoked`, not an old cached summary. Code may clear the browser view, but cannot erase content a client/vendor already received. A user may explicitly create a clean private session; that does not restore revoked context.

No file/model tool is added by opening the picker. The browser maintains unsaved candidate changes locally and refuses to apply them until a new manual artifact is saved. Previews render inert text; no raw HTML/Markdown execution. See [exact command shapes](CONTEXT-FLOW-IMPLEMENTATION.md) and [the packaged UI](../../web/context-flow.js). Real HTTP/auth/source checks belong in the product gate and must be recorded against their executed commit; mocked browser transport does not establish those results.

## Phase 38 — team shared-draft browser protocol

When compiled with `multiplayer`, team mode exposes explicit collaboration routes in addition to each participant's private controller:

- `GET /api/team/collaborators`
- `GET /api/team/shared-sessions`
- `GET /api/team/session/collaboration`
- `POST /api/team/session/mode`
- `POST /api/team/session/share`
- `POST /api/team/session/open-shared`
- `POST /api/team/draft/open|status|update|submit|submission|recover`
- `POST /api/team/draft/presence|presence/list`

These routes never accept an actor/payer/credential authority supplied by the browser. Session sharing is owner-explicit, draft updates are bounded Yjs-compatible V1 bytes, and server-assigned accepted revisions plus stable-user contributor identity are authoritative. Presence is ephemeral and separately bounded.

The Solid client lazy-loads the pinned Yjs collaboration chunk only after collaboration is activated. A nonempty private composer presents an explicit **Share this draft** / **Keep private** choice. Local editing paints immediately; Send first flushes pending updates, refreshes the accepted snapshot, and submits its exact digest/revision/target. SSE carries authorized `draft_changed`, `draft_presence_changed`, `draft_scope_changed`, `draft_submitted` and `draft_settled` notifications.

A peer-owned shared Session cannot use ordinary `/api/prompts`, fork, checkpoint, reset or context mutation. Only exact `draft.submit` enters the existing durable prompt receipt/journal path, preserving no-replay and duplicate-request semantics.
